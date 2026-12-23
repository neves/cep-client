import { expect, test } from "bun:test";
import { criarClienteCep } from "./cep2.js";
import { criarClienteCep as criarCEP1 } from "./cep1.js";
import { converter } from "../tools/cep2.js";

const original = await Bun.file(new URL("./amostra.bin", import.meta.url)).bytes();
const bin = await converter(original);
const sp = { municipio: "São Paulo", uf: "SP" };
const url = "amostra.bin";

function simular(falhas: number[] = []) {
  const pedidos: string[] = [];
  const cliente = criarClienteCep({
    url,
    fetch: async (alvo, init) => {
      expect(alvo).toBe(url);
      const range = new Headers(init.headers).get("Range")!;
      pedidos.push(range);
      if (falhas.includes(pedidos.length)) return new Response(null, { status: 503 });
      const [, a, b] = /^bytes=(\d+)-(\d+)$/.exec(range)!;
      return new Response(bin.slice(+a, +b + 1), {
        status: 206,
        headers: { "Content-Range": `bytes ${a}-${b}/${bin.length}` },
      });
    },
  });
  return { cliente, pedidos };
}

test("CEP2 preserva os 515 endereços e a ordem nacional em faixas intercaladas", async () => {
  const referencia = criarCEP1({ url, fetch: async () => new Response(original) });
  const { cliente, pedidos } = simular();
  const ceps = await referencia.sugerirCeps("0", 1000);
  expect(await cliente.sugerirCeps("0", 1000)).toEqual(ceps);
  expect(await cliente.sugerirCeps("01001-0", 2)).toEqual(ceps.slice(0, 2));
  expect(await cliente.buscarMunicipios("vila")).toEqual(await referencia.buscarMunicipios("vila"));
  expect(await cliente.buscarCep("01001128")).toBeNull();
  expect(pedidos).toHaveLength(2);
  const ultimos = await referencia.sugerirCeps("9");
  expect(await cliente.sugerirCeps("9")).toEqual(ultimos);
  ceps.push(...ultimos);
  expect(ceps).toHaveLength(515);
  for (const { cep } of ceps)
    expect(await cliente.buscarCep(cep)).toEqual(await referencia.buscarCep(cep));
  expect(pedidos).toHaveLength(7);
});

test("CEP2 compartilha requisições, repete após erro e protege o cache de mutações", async () => {
  const { cliente, pedidos } = simular([1, 4]);
  await expect(cliente.buscarCep("01001000")).rejects.toThrow("503");
  await expect(cliente.buscarCep("01001000")).rejects.toThrow("503");
  const [a, b] = await Promise.all([cliente.buscarCep("01001-000"), cliente.buscarCep("01001001")]);
  expect(b?.bairro).toBe("Centro");
  a!.logradouro = "Alterado";
  expect((await cliente.buscarCep("01001000"))?.logradouro).toBe("Praça da Sé");
  expect(pedidos).toHaveLength(5);
});

test("CEP2 usa o catálogo, o anexo, os intervalos e a busca da cidade inteira", async () => {
  const referencia = criarCEP1({ url, fetch: async () => new Response(original) });
  const { cliente, pedidos } = simular();
  expect(await cliente.listarBairros(sp)).toEqual(["Sé", "Centro"]);
  expect(await cliente.listarBairros({ ...sp, uf: "XX" })).toEqual([]);
  const filtros = [
    { municipio: "sao paulo", uf: "sp", bairro: "se", logradouro: "praca da se", limite: 1 },
    { ...sp, bairro: "Centro", logradouro: "praca da se" },
    { ...sp, logradouro: "numero 512" },
    { ...sp, logradouro: "flores", limite: 2 },
    { ...sp, logradouro: "Praça da Sé", bairro: "Inexistente" },
    { ...sp, logradouro: "Praça da Sé", uf: "XX" },
  ];
  for (const filtro of filtros)
    expect(await cliente.buscarEndereco(filtro)).toEqual(await referencia.buscarEndereco(filtro));
  expect(pedidos).toHaveLength(6);
});

test("CEP2 valida antes de acessar a rede e reaproveita uma resposta HTTP 200", async () => {
  let pedidos = 0;
  const cliente = criarClienteCep({
    url,
    fetch: async () => {
      pedidos++;
      return new Response(bin);
    },
  });
  expect(() => criarClienteCep({ url: " " })).toThrow(TypeError);
  await expect(cliente.buscarCep("123")).rejects.toThrow(TypeError);
  await expect(cliente.sugerirCeps("A")).rejects.toThrow(TypeError);
  await expect(cliente.buscarMunicipios("a", 0)).rejects.toThrow(RangeError);
  expect(await cliente.buscarEndereco({ ...sp, logradouro: " " })).toEqual([]);
  expect(await cliente.buscarMunicipios(" ")).toEqual([]);
  expect(pedidos).toBe(0);
  expect((await cliente.buscarCep("01001000"))?.bairro).toBe("Sé");
  expect((await cliente.buscarCep("99999999"))?.bairro).toBe("Jardim");
  expect(pedidos).toBe(1);
});

test("CEP2 rejeita versão incorreta e tabela que não cobre o arquivo", async () => {
  const extra = new Uint8Array(bin.length + 1);
  extra.set(bin);
  new DataView(extra.buffer).setUint32(4, extra.length, true);
  for (const dados of [original, bin.slice(0, 12), extra]) {
    const cliente = criarClienteCep({ url, fetch: async () => new Response(dados) });
    await expect(cliente.buscarCep("01001000")).rejects.toThrow("CEP2");
  }
});

test("CEP2 rejeita saltos truncados, blocos malformados e referências fora do município", async () => {
  // Um município com um CEP, um bloco e um catálogo. "$" codifica o salto 1.
  function compactar(valor: unknown) {
    return Bun.gzipSync(new TextEncoder().encode(JSON.stringify(valor))).slice();
  }
  function amostra(deltas: string, linha: unknown, intervalo: number[]) {
    const bloco = compactar([linha]),
      catalogo = compactar([["Sé", [intervalo]]]);
    const tabela = compactar([
      [bloco.length, catalogo.length],
      [[sp.municipio, sp.uf, 0, 1]],
      [[0, deltas]],
    ]);
    const cabecalho = new DataView(new ArrayBuffer(12));
    cabecalho.setUint32(0, 0x43455032);
    cabecalho.setUint32(4, 12 + tabela.length + bloco.length + catalogo.length, true);
    cabecalho.setUint32(8, 12 + tabela.length, true);
    const dados = new Blob([cabecalho, tabela, bloco, catalogo]);
    return criarClienteCep({ url, fetch: async () => new Response(dados) });
  }
  const linha = ["Rua A", "Sé", null];
  const parcial = amostra("$4", linha, [0, 1]);
  await expect(parcial.buscarCep("00000001")).rejects.toThrow("CEP2");
  const campo = amostra("$", [123, "Sé", null], [0, 1]);
  await expect(campo.buscarCep("00000001")).rejects.toThrow("CEP2");
  const fora = amostra("$", linha, [0, 2]);
  await expect(fora.listarBairros(sp)).rejects.toThrow("CEP2");
});

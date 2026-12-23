import { expect, test } from "bun:test";
import { criarClienteCep, type OpcoesCep } from "../src/index.js";

// Saída do gerador de cep com três municípios fictícios, 515 CEPs,
// três formatos de bloco e um anexo de bairro. Não requer a base nacional.
const bin = await Bun.file(new URL("./amostra.bin", import.meta.url)).bytes();
const url = "https://cdn.example.com/dados/amostra.bin?v=1";
const sp = { municipio: "São Paulo", uf: "SP" };

function simular(interceptar?: (pedido: number) => Response | undefined) {
  const pedidos: string[] = [];
  const fetch: OpcoesCep["fetch"] = async (alvo, init) => {
    expect(alvo).toBe(url);
    const range = new Headers(init.headers).get("Range") ?? "";
    pedidos.push(range);
    const resposta = interceptar?.(pedidos.length);
    if (resposta) return resposta;
    const partes = /^bytes=(\d+)-(\d+)$/.exec(range);
    if (!partes) throw new Error("Range ausente");
    const a = Number(partes[1]),
      b = Number(partes[2]);
    return new Response(bin.slice(a, b + 1), {
      status: 206,
      headers: { "Content-Range": `bytes ${a}-${b}/${bin.length}` },
    });
  };
  return { cliente: criarClienteCep({ url: new URL(url), fetch }), pedidos };
}

test("valida antes de usar a rede e distingue entrada inválida de CEP ausente", async () => {
  expect(() => criarClienteCep({ url: " " })).toThrow(TypeError);
  const { cliente, pedidos } = simular();
  await expect(cliente.buscarCep("1001000")).rejects.toThrow(TypeError);
  await expect(cliente.sugerirCeps("0100A")).rejects.toThrow(TypeError);
  await expect(cliente.sugerirCeps("01", 0)).rejects.toThrow(RangeError);
  expect(pedidos).toHaveLength(0);
  expect(await cliente.buscarCep("00000000")).toBeNull();
  expect(await cliente.buscarCep("01001128")).toBeNull();
  expect(pedidos).toHaveLength(2);
});

test("sugere CEPs e municípios usando só os índices", async () => {
  const { cliente, pedidos } = simular();
  expect(await cliente.sugerirCeps("01001-0", 2)).toEqual([
    { ...sp, cep: "01001000" },
    { ...sp, cep: "01001001" },
  ]);
  expect(await cliente.sugerirCeps("99999999")).toEqual([
    { municipio: "Vila Nova", uf: "MG", cep: "99999999" },
  ]);
  expect(await cliente.buscarMunicipios("sao paulo")).toEqual([sp]);
  expect(await cliente.buscarMunicipios("Vila Nova PR")).toEqual([
    { municipio: "Vila Nova", uf: "PR" },
  ]);
  expect(pedidos[0]).toBe("bytes=0-23");
  expect(pedidos).toHaveLength(2);
});

test("consultas simultâneas compartilham o índice e o bloco", async () => {
  const { cliente, pedidos } = simular();
  const primeira = cliente.buscarCep("01001-000");
  const segunda = cliente.buscarCep("01001001");
  const resultado = await primeira;
  expect(resultado).toEqual({
    ...sp,
    cep: "01001000",
    logradouro: "Praça da Sé",
    bairro: "Sé",
    complemento: "lado ímpar",
  });
  expect((await segunda)?.bairro).toBe("Centro");
  if (resultado) resultado.logradouro = "Alterado";
  expect((await cliente.buscarCep("01001000"))?.logradouro).toBe("Praça da Sé");
  expect(pedidos).toHaveLength(3);
});

test("resolve faixas intercaladas, blocos parciais e campos nulos", async () => {
  const { cliente } = simular();
  expect(await cliente.buscarCep("01001500")).toEqual({
    municipio: "Vila Nova",
    uf: "PR",
    cep: "01001500",
    logradouro: null,
    bairro: null,
    complemento: null,
  });
  expect((await cliente.buscarCep("01002000"))?.logradouro).toBe("Alameda 128");
  expect((await cliente.buscarCep("01002384"))?.complemento).toBe("número 512");
  expect((await cliente.buscarCep("99999-999"))?.logradouro).toBe("Rua Final");
});

test("busca por anexo de bairro, blocos compartilhados e cidade inteira", async () => {
  const { cliente, pedidos } = simular();
  expect(await cliente.listarBairros(sp)).toEqual(["Sé", "Centro"]);
  const filtro = { municipio: "sao paulo", uf: "sp", bairro: "se", logradouro: "praca da se" };
  expect((await cliente.buscarEndereco(filtro)).map((r) => r.cep)).toEqual(["01001000"]);
  expect(pedidos).toHaveLength(4);
  expect(await cliente.buscarEndereco({ ...filtro, bairro: "Inexistente" })).toEqual([]);
  expect(pedidos).toHaveLength(4);
  expect((await cliente.buscarEndereco({ ...filtro, bairro: "Centro" })).map((r) => r.cep)).toEqual(
    ["01001001"],
  );
  expect((await cliente.buscarEndereco({ ...sp, logradouro: "numero 512" }))[0]?.cep).toBe(
    "01002384",
  );
  expect(await cliente.buscarEndereco({ ...sp, logradouro: "flores", limite: 2 })).toHaveLength(2);
});

test("reutiliza o arquivo se o servidor ignorar Range", async () => {
  const { cliente, pedidos } = simular(() => new Response(bin));
  expect((await cliente.buscarCep("01001000"))?.bairro).toBe("Sé");
  expect((await cliente.buscarCep("99999999"))?.bairro).toBe("Jardim");
  expect(pedidos).toHaveLength(1);
});

test("permite repetir após falhas no índice e no bloco", async () => {
  const { cliente, pedidos } = simular((n) =>
    n === 1 || n === 4 ? new Response(null, { status: 503 }) : undefined,
  );
  await expect(cliente.buscarCep("01001000")).rejects.toThrow("503");
  await expect(cliente.buscarCep("01001000")).rejects.toThrow("503");
  expect((await cliente.buscarCep("01001000"))?.bairro).toBe("Sé");
  expect(pedidos).toHaveLength(5);
});

test("rejeita respostas incompatíveis, truncadas ou com intervalos incorretos", async () => {
  const casos: [Response, string][] = [
    [new Response(new Uint8Array(24)), "CEP1"],
    [new Response(bin.slice(0, 24)), "Cabeçalho"],
    [new Response(null, { status: 206 }), "Content-Range"],
    [
      new Response(bin.slice(0, 24), {
        status: 206,
        headers: { "Content-Range": `bytes 1-24/${bin.length}` },
      }),
      "Content-Range",
    ],
    [
      new Response(bin.slice(0, 23), {
        status: 206,
        headers: { "Content-Range": `bytes 0-23/${bin.length}` },
      }),
      "incompleto",
    ],
  ];
  for (const [resposta, erro] of casos) {
    const { cliente } = simular(() => resposta);
    await expect(cliente.buscarCep("01001000")).rejects.toThrow(erro);
  }
});

test("distingue municípios homônimos na busca por prefixo", async () => {
  const { cliente } = simular();
  expect(await cliente.buscarMunicipios("vila")).toEqual([
    { municipio: "Vila Nova", uf: "PR" },
    { municipio: "Vila Nova", uf: "MG" },
  ]);
});

test("rejeita download completo menor que o cabeçalho", async () => {
  const { cliente } = simular(() => new Response(bin.slice(0, 23)));
  await expect(cliente.buscarCep("01001000")).rejects.toThrow("Tamanho incorreto");
});

test("rejeita faixa municipal que não começa no primeiro CEP", async () => {
  const dados = bin.slice();
  const view = new DataView(dados.buffer, dados.byteOffset);
  const inicio = 24 + view.getUint32(12, true);
  const nomes = Bun.gzipSync(new TextEncoder().encode('1001001 "São Paulo · SP"'));
  dados.set(nomes, inicio);
  view.setUint32(16, nomes.length, true);
  const { cliente } = simular(() => new Response(dados));
  await expect(cliente.buscarCep("01001000")).rejects.toThrow("Faixa municipal inválida");
});

test("rejeita bytes excedentes após o último bloco da tabela", async () => {
  const dados = new Uint8Array(bin.length + 1);
  dados.set(bin);
  new DataView(dados.buffer).setUint32(4, dados.length, true);
  const { cliente } = simular(() => new Response(dados));
  await expect(cliente.buscarCep("01001000")).rejects.toThrow("Tabela de posições incompatível");
});

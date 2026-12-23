import { expect, test } from "bun:test";
import { criarClienteCep } from "../src/index.js";
import { criarClienteCep as referencia } from "./cep1.js";
import { converter } from "../tools/cep2.js";
import { regionalizar } from "../tools/cep3.js";

const original = await Bun.file(new URL("./amostra.bin", import.meta.url)).bytes();
const anterior = await converter(original);
const bin = await regionalizar(anterior, null);
const url = "cep3.bin";
const sp = { municipio: "São Paulo", uf: "SP" };
function simular(falha = 0, dados = bin) {
  const pedidos: number[] = [];
  const cliente = criarClienteCep({
    url,
    fetch: async (_, init) => {
      const headers = new Headers(init.headers);
      expect(headers.get("Accept-Encoding")).toBe("identity");
      const [, a, b] = /^bytes=(\d+)-(\d+)$/.exec(headers.get("Range")!)!;
      const parte = dados.slice(+a, +b + 1);
      pedidos.push(parte.length);
      if (pedidos.length === falha) return new Response(null, { status: 503 });
      return new Response(parte, {
        status: 206,
        headers: { "Content-Range": `bytes ${a}-${b}/${dados.length}` },
      });
    },
  });
  return { cliente, pedidos };
}

test("CEP3 lê só a região e um bloco e compartilha pedidos em andamento", async () => {
  const { cliente, pedidos } = simular();
  await expect(cliente.buscarCep("10")).rejects.toThrow(TypeError);
  await expect(cliente.sugerirCeps("01", 0)).rejects.toThrow(RangeError);
  expect(pedidos).toHaveLength(0);
  const [a, b] = await Promise.all([cliente.buscarCep("01001-000"), cliente.buscarCep("01001001")]);
  expect(a?.bairro).toBe("Sé");
  expect(b?.bairro).toBe("Centro");
  expect(pedidos[0]).toBe(16);
  expect(pedidos).toHaveLength(3);
  expect(pedidos.reduce((a, b) => a + b)).toBeLessThan(4096);
  a!.bairro = "alterado";
  expect((await cliente.buscarCep("01001000"))?.bairro).toBe("Sé");
  expect(await cliente.buscarCep("01001128")).toBeNull();
  expect(pedidos).toHaveLength(3);
  expect(await cliente.buscarCep("00000000")).toBeNull();
  expect(pedidos.at(-1)).toBe(16);
});
test("CEP3 recupera falhas e aceita resposta completa", async () => {
  const { cliente } = simular(2);
  await expect(cliente.buscarCep("01001000")).rejects.toThrow("503");
  expect((await cliente.buscarCep("01001000"))?.bairro).toBe("Sé");
  let chamadas = 0;
  const completo = criarClienteCep({
    url,
    fetch: async () => {
      chamadas++;
      return new Response(bin);
    },
  });
  const ref = referencia({ url, fetch: async () => new Response(original) });
  for (const prefixo of ["0", "9", "01001-0"]) {
    const ceps = await ref.sugerirCeps(prefixo, 1000);
    expect(await completo.sugerirCeps(prefixo, 1000)).toEqual(ceps);
    for (const { cep } of ceps)
      expect(await completo.buscarCep(cep)).toEqual(await ref.buscarCep(cep));
  }
  expect(chamadas).toBe(1);
});
test("CEP3 consulta município, bairro, anexo e cidade inteira", async () => {
  const { cliente } = simular();
  const ref = referencia({ url, fetch: async () => new Response(original) });
  expect(await cliente.buscarMunicipios("vila")).toEqual(await ref.buscarMunicipios("vila"));
  expect(await cliente.listarBairros(sp)).toEqual(await ref.listarBairros(sp));
  expect(await cliente.listarBairros({ ...sp, uf: "XX" })).toEqual([]);
  for (const bairro of ["se", "Centro", undefined]) {
    const filtro = { municipio: "sao paulo", uf: "sp", logradouro: "praça da sé", bairro };
    expect(await cliente.buscarEndereco(filtro)).toEqual(await ref.buscarEndereco(filtro));
  }
});
test("CEP3 rejeita diretório incorreto e conversão de outra versão", async () => {
  await expect(regionalizar(original)).rejects.toThrow("CEP2");
  const dados = bin.slice();
  dados[800] = 0;
  const c = criarClienteCep({ url, fetch: async () => new Response(dados) });
  await expect(c.buscarCep("01001000")).rejects.toThrow("CEP3");
});

test("CEP3 omite o complemento nas duas buscas e não o usa como termo", async () => {
  const { cliente } = simular();
  const endereco = { ...sp, cep: "01001000", logradouro: "Praça da Sé", bairro: "Sé" };
  expect(await cliente.buscarCep(endereco.cep)).toEqual(endereco);
  expect(await cliente.buscarEndereco({ ...sp, bairro: "Sé", logradouro: "Praça da Sé" })).toEqual([
    endereco,
  ]);
  expect(await cliente.buscarEndereco({ ...sp, logradouro: "numero 512" })).toEqual([]);
});

test("CEP3 inclui IBGE e DDD nas buscas e sugestões sem pedidos extras", async () => {
  const dados = await regionalizar(anterior, {
    "São Paulo · SP": [3550308, 11],
    "Vila Nova · PR": [4100001, 41],
    "Vila Nova · MG": [3100001, 31],
  });
  const { cliente, pedidos } = simular(0, dados);
  const cidade = { ...sp, codigoIbge: 3550308, ddd: 11 };
  const sugestao = { ...cidade, cep: "01001000" };
  const endereco = { ...sugestao, logradouro: "Praça da Sé", bairro: "Sé" };
  expect(await cliente.buscarCep(sugestao.cep)).toEqual(endereco);
  expect(pedidos.length).toBe(3);
  expect(await cliente.sugerirCeps("01001", 1)).toEqual([sugestao]);
  expect(await cliente.buscarMunicipios("sao paulo")).toEqual([cidade]);
  expect(await cliente.buscarEndereco({ ...sp, bairro: "Sé", logradouro: "Praça da Sé" })).toEqual([
    endereco,
  ]);
  await expect(regionalizar(anterior, {})).rejects.toThrow("Códigos ausentes");
});

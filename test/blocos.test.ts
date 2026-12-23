import { expect, test } from "bun:test";
import { abrirBlocos } from "../src/blocos.js";
import type { Cidade } from "../src/indice.js";

function cidade(inicio = 0): Cidade {
  return {
    municipio: "Teste",
    uf: "SP",
    total: 1,
    faixas: [],
    blocos: [inicio, inicio + 1],
    bairros: [inicio + 1, inicio + 2],
    extras: new Map([[0, [inicio + 2, inicio + 3]]]),
  };
}

function compactar(valor: unknown) {
  return Bun.gzipSync(new TextEncoder().encode(JSON.stringify(valor))).slice();
}

test("rejeita formatos desconhecidos e endereços com campos inválidos", async () => {
  for (const [dados, erro] of [
    [[3, []], "Formato de bloco desconhecido"],
    [[0, [[42, null, null]]], "Bloco de endereços inválido"],
  ] as const) {
    const bytes = compactar(dados);
    const blocos = abrirBlocos({ tamanho: bytes.length, ler: async () => bytes }, () => 1);
    await expect(blocos.faixa({ ...cidade(), blocos: [0, bytes.length] }, 0, 0)).rejects.toThrow(
      erro,
    );
  }
});

test("rejeita catálogo fora dos limites e anexo com salto zero", async () => {
  const dados = [
    compactar([["Centro", [0, 1]]]),
    compactar([["Centro", []]]),
    compactar([[0, "Rua A"]]),
  ];
  const blocos = abrirBlocos({ tamanho: 3, ler: async (inicio) => dados[inicio] }, () => 1);
  await expect(blocos.rotas({ ...cidade(), bairros: [0, 1] })).rejects.toThrow(
    "Catálogo de bairros inválido",
  );
  await expect(blocos.enderecos(cidade(), "Centro")).rejects.toThrow("Anexo de bairro inválido");
});

test("descarta o catálogo mais antigo ao ultrapassar 16 municípios", async () => {
  const pedidos: number[] = [];
  const bytes = compactar([]);
  const blocos = abrirBlocos(
    {
      tamanho: 18,
      ler: async (inicio) => {
        pedidos.push(inicio);
        return bytes;
      },
    },
    () => 1,
  );
  for (let i = 0; i < 17; i++) await blocos.rotas(cidade(i));
  await blocos.rotas(cidade(16));
  expect(pedidos).toHaveLength(17);
  await blocos.rotas(cidade(0));
  expect(pedidos).toHaveLength(18);
  expect(pedidos.at(-1)).toBe(1);
});

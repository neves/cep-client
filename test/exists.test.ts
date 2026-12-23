import { expect, test } from "bun:test";
import { criarClienteExists } from "../src/index.js";
import { gerarExists, regionais } from "../tools/exists.js";
const bin = gerarExists(await Bun.file(new URL("./amostra.bin", import.meta.url)).bytes());
test("exists baixa uma vez, compartilha chamadas e preserva zeros", async () => {
  let chamadas = 0;
  const { exists } = criarClienteExists({
    url: "exists.bin",
    fetch: async (_, init) => {
      chamadas++;
      expect(new Headers(init.headers).has("Range")).toBe(false);
      return new Response(bin);
    },
  });
  await expect(exists("01001")).rejects.toThrow(TypeError);
  expect(chamadas).toBe(0);
  expect(await Promise.all([exists("01001-000"), exists("00000000"), exists("99999999")])).toEqual([
    true,
    false,
    true,
  ]);
  expect(await exists("01001000")).toBe(true);
  expect(chamadas).toBe(1);
});
test("exists descarta falhas HTTP e índices inválidos ou incompletos", async () => {
  const respostas = [
    new Response(null, { status: 503 }),
    new Response("inválido"),
    new Response(bin.slice(0, -1)),
    new Response(bin),
  ];
  const { exists } = criarClienteExists({
    url: "exists.bin",
    fetch: async () => respostas.shift()!,
  });
  for (let i = 0; i < 3; i++) await expect(exists("01001000")).rejects.toThrow();
  expect(await exists("01001000")).toBe(true);
});

test("exists encontra limites, lacunas e o bloco final incompleto", async () => {
  // 130 CEPs pares com um salto de dois bytes no segundo bloco.
  const dados = new Uint8Array(8 + 131);
  dados.set([67, 69, 88, 49, 130, 0, 0, 0]);
  dados.fill(2, 8);
  dados.set([128, 1], 8 + 65);
  const { exists } = criarClienteExists({ url: "teste", fetch: async () => new Response(dados) });
  for (let i = 0; i <= 390; i++) {
    const esperado = i > 0 && i % 2 === 0 && (i <= 130 || (i >= 258 && i <= 386));
    expect(await exists(String(i).padStart(8, "0"))).toBe(esperado);
  }
});

test("exists regional compartilha por prefixo e repete só o download que falhou", async () => {
  const arquivos = regionais(bin);
  const urls: string[] = [];
  const { exists } = criarClienteExists({
    url: "/base/{prefix}.bin",
    fetch: async (url) => {
      urls.push(url);
      if (urls.length === 2) return new Response(null, { status: 503 });
      return new Response(arquivos[Number(url.slice(6, 8))]);
    },
  });
  expect(await Promise.all([exists("01001-000"), exists("01001000")])).toEqual([true, true]);
  await expect(exists("99999999")).rejects.toThrow();
  expect(await exists("99999999")).toBe(true);
  expect(await exists("00000000")).toBe(false);
  expect(await exists("01001000")).toBe(true);
  expect(urls).toEqual(["/base/01.bin", "/base/99.bin", "/base/99.bin", "/base/00.bin"]);
});

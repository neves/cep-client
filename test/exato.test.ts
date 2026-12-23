import { test, expect } from "bun:test";
import { gerarRegiao } from "../tools/exato.js";
import { criarClienteCep } from "../src/index.js";
test("consulta regional com colisão, cache, prefixo vazio e nova tentativa", async () => {
  const { file, count, width } = gerarRegiao([
    [1001000, "São Paulo", "SP", 3550308, 11, "Praça da Sé", "Sé"],
    [1001001, "São Paulo", "SP", 3550308, 11, null, null],
  ]);
  let chamadas = 0;
  const cliente = criarClienteCep({
    url: "cep3",
    regionais: { url: "regiao/{prefix}.bin", tabela: [[count, width], ...Array(9).fill([0, 0])] },
    fetch: async (url, init) => {
      expect(url).toBe("regiao/0.bin");
      expect(new Headers(init.headers).get("Range")).toBe("bytes=0-" + (width - 1));
      if (++chamadas === 1) return new Response(null, { status: 503 });
      return new Response(file, {
        status: 206,
        headers: { "Content-Range": "bytes 0-" + (width - 1) + "/" + width },
      });
    },
  });
  await expect(cliente.buscarCep("01001000")).rejects.toThrow("503");
  const [a, b] = await Promise.all([cliente.buscarCep("01001-000"), cliente.buscarCep("01001001")]);
  expect(a).toEqual({
    cep: "01001000",
    municipio: "São Paulo",
    uf: "SP",
    codigoIbge: 3550308,
    ddd: 11,
    logradouro: "Praça da Sé",
    bairro: "Sé",
  });
  expect(b?.logradouro).toBeNull();
  expect(await cliente.buscarCep("01001002")).toBeNull();
  expect(await cliente.buscarCep("99999999")).toBeNull();
  await expect(cliente.buscarCep("0100")).rejects.toThrow(TypeError);
  expect(chamadas).toBe(2);
});

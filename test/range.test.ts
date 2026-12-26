import { expect, test } from "bun:test";
import { criarClienteRange } from "../src/range.js";

const intervalo = "42508288-42509311";
const contentRange = "bytes " + intervalo + "/256000000";

// Vetor independente do gerador. Um registro sem localização precede o CEP desejado.
function pagina(gzip = false) {
  const page = Buffer.alloc(1024);
  page[2] = 2;
  page[3] = 1;
  page[4] = +gzip;
  page.writeUInt32LE(1044 + 2736 * 4096 + 2 ** 25, 5);
  page.writeUInt16LE(100, 23);
  page.writeUInt16LE(10212, 32);
  page.writeUIntLE(3550308, 34, 3);
  page[37] = 128 + 11;
  page[40] = 32 + 5;
  page.writeUInt16LE(150, 41);
  page.writeUInt16LE(200, 43);
  const raw = Buffer.from("A\x1fSP\0São Paulo\x1fSP\x1fPraça da Sé\x1fSé");
  const bytes = gzip ? Bun.gzipSync(raw) : raw;
  page.set(bytes, 45);
  page.writeUInt16LE(45 + bytes.length);
  return page;
}

function resposta(page: Uint8Array<ArrayBuffer>, header = contentRange) {
  return new Response(page, { status: 206, headers: { "Content-Range": header } });
}

for (const gzip of [false, true]) {
  test("uma consulta, resto e quociente, geo e SIAFI zero, gzip=" + gzip, async () => {
    let chamadas = 0;
    const cliente = criarClienteRange({
      url: "/range-v1.bin",
      fetch: async (url, init) => {
        chamadas++;
        expect(url).toBe("/range-v1.bin");
        expect(init.redirect).toBe("error");
        expect(new Headers(init.headers).get("Range")).toBe("bytes=" + intervalo);
        return resposta(pagina(gzip));
      },
    });
    expect(await cliente.buscarCep("01001-000")).toEqual({
      cep: "01001000",
      municipio: "São Paulo",
      uf: "SP",
      codigoIbge: 3550308,
      ddd: 11,
      siafi: 0,
      categoria: "logradouro",
      logradouro: "Praça da Sé",
      tipoLogradouro: "Praça",
      bairro: "Sé",
      unidade: null,
      localidade: null,
      complemento: null,
      latitude: -23.557,
      longitude: -46.636,
    });
    expect(chamadas).toBe(1);
  });
}

test("sem ponto, tipo explícito e campos opcionais nulos", async () => {
  const page = pagina();
  page[37] = 0;
  page.writeUInt16LE(65535, 38);
  page[40] = 31;
  const bytes = Buffer.from("A\x1fSP\0São Paulo\x1fSP\x1fSé\x1f\x1f\x1f\x1f\x1fPraça");
  page.set(bytes, 41);
  page.writeUInt16LE(41 + bytes.length);
  const cliente = criarClienteRange({ url: "/", fetch: async () => resposta(page) });
  expect(await cliente.buscarCep("01001000")).toMatchObject({
    ddd: null,
    siafi: null,
    categoria: null,
    longitude: null,
    latitude: null,
    tipoLogradouro: "Praça",
  });
});

test("CEP inválido não faz requisição e ausência não descompacta os textos", async () => {
  let chamadas = 0;
  const page = pagina(true);
  page.writeUInt16LE(1, 32);
  page.fill(0, 45);
  const cliente = criarClienteRange({
    url: "/",
    fetch: async () => {
      chamadas++;
      return resposta(page);
    },
  });
  await expect(cliente.buscarCep("0101")).rejects.toThrow(TypeError);
  expect(chamadas).toBe(0);
  expect(await cliente.buscarCep("01001000")).toBeNull();
  expect(chamadas).toBe(1);
  page.writeUInt16LE(23);
  page[2] = page[4] = 0;
  expect(await cliente.buscarCep("01001000")).toBeNull();
});

test("cancela o corpo de uma resposta 200, sem segunda tentativa", async () => {
  let cancelado = false;
  const cliente = criarClienteRange({
    url: "/",
    fetch: async () =>
      new Response(
        new ReadableStream({
          cancel() {
            cancelado = true;
          },
        }),
      ),
  });
  await expect(cliente.buscarCep("01001000")).rejects.toThrow("Range");
  expect(cancelado).toBe(true);
});

test("recusa intervalo, comprimento, versão, flags e registros inválidos", async () => {
  const erros = [resposta(pagina(), "bytes 0-1023/256000000"), resposta(pagina().subarray(1))];
  for (const [i, v] of [
    [1, 5],
    [2, 100],
    [3, 2],
    [4, 2],
    [40, 255],
  ]) {
    const page = pagina();
    page[i] = v;
    erros.push(resposta(page));
  }
  for (const erro of erros) {
    const cliente = criarClienteRange({ url: "/", fetch: async () => erro });
    await expect(cliente.buscarCep("01001000")).rejects.toThrow();
  }
});

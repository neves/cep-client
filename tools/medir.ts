import { brotliCompressSync, gzipSync } from "node:zlib";
import type { ClienteCep, OpcoesCep } from "../src/index.js";
import { carregarIndice } from "../src/indice.js";
import type { Bytes } from "../src/remoto.js";

const [cep1, cep3] = Bun.argv.slice(2);
if (!cep1 || !cep3) throw new Error("Informe CEP1 e a versão convertida da mesma base.");

async function abrir(nome: string, dados: Bytes) {
  const modulo = new URL(
    `../${nome === "index" ? "dist" : ".tmp"}/${nome}.min.js`,
    import.meta.url,
  );
  const js = await Bun.file(modulo).bytes();
  const { criarClienteCep }: { criarClienteCep: (opcoes: OpcoesCep) => ClienteCep } = await import(
    modulo.href
  );
  const tamanho = {
    js: js.length,
    gzip: gzipSync(js, { level: 9 }).length,
    brotli: brotliCompressSync(js).length,
    base: dados.length,
    pedidos: 0,
    bytes: 0,
  };
  const cliente = criarClienteCep({
    url: nome,
    fetch: async (_, init) => {
      const faixa = new Headers(init.headers).get("Range")!;
      const [, a, b] = /^bytes=(\d+)-(\d+)$/.exec(faixa)!;
      const parte = dados.slice(+a, +b + 1);
      tamanho.pedidos++;
      tamanho.bytes += parte.length;
      return new Response(parte, {
        status: 206,
        headers: { "Content-Range": `bytes ${a}-${b}/${dados.length}` },
      });
    },
  });
  return { cliente, tamanho };
}

const dados = await Bun.file(cep1).bytes();
const { ceps, cidades } = await carregarIndice({
  tamanho: dados.length,
  ler: async (a, b) => dados.subarray(a, b),
});
const ref = await Bun.build({ entrypoints: ["test/cep1.ts"], target: "browser", minify: true });
await Bun.write(".tmp/cep1.min.js", ref.outputs[0]);
const antes = await abrir("cep1", dados),
  depois = await abrir("index", await Bun.file(cep3).bytes());
let total = 0;
async function comparar<T>(consulta: (cliente: ClienteCep) => Promise<T>) {
  const esperado = await consulta(antes.cliente);
  const obtido = await consulta(depois.cliente);
  const comum = JSON.parse(
    JSON.stringify(obtido, (k, v) => (k === "codigoIbge" || k === "ddd" ? undefined : v)),
  );
  if (!Bun.deepEquals(esperado, comum))
    throw new Error(
      `Divergência na consulta ${total + 1}: ${JSON.stringify([esperado, obtido]).slice(0, 500)}`,
    );
  total++;
  return esperado;
}
await comparar((c) => c.buscarCep("01001-000"));
console.log("Primeira consulta a 01001-000 (bytes sem cabeçalhos HTTP)");
console.table({ CEP1: antes.tamanho, CEP3: depois.tamanho });

{
  const antes = depois.tamanho.bytes;
  await depois.cliente.buscarCep("01001-000");
  console.log("Repetição com cache (bytes)", depois.tamanho.bytes - antes);
  await depois.cliente.buscarCep("01001001");
  console.log("CEP vizinho (bytes)", depois.tamanho.bytes - antes);
}
// Amostra determinística de consultas pontuais e das mudanças de faixa.
for (let i = 0; i < ceps.length; i += 4717) {
  const cep = String(ceps[i]).padStart(8, "0");
  const endereco = await comparar((c) => c.buscarCep(cep));
  if (!endereco) throw new Error(`CEP ausente: ${cep}`);
  await comparar((c) => c.sugerirCeps(cep.slice(0, 1 + (i % 8)), 17));
  await comparar((c) => c.buscarMunicipios(endereco.municipio.slice(0, 2)));
  const { bairro, logradouro, municipio, uf } = endereco;
  if (logradouro && bairro && i % 5 === 0)
    await comparar((c) => c.buscarEndereco({ municipio, uf, logradouro, bairro: bairro.trim() }));
}
for (const cidade of cidades.values()) {
  for (const { nacional } of cidade.faixas.slice(1)) {
    const cep = String(ceps[nacional]).padStart(8, "0");
    await comparar((c) => c.buscarCep(cep));
    await comparar((c) => c.sugerirCeps(cep.slice(0, 4), 7000));
  }
}
for (const cidade of cidades.values()) await comparar((c) => c.listarBairros(cidade));
for (const filtro of [
  { municipio: "sao paulo", uf: "sp", logradouro: "sé" },
  { municipio: "Rio de Janeiro", uf: "RJ", logradouro: "rua", limite: 6 },
  { municipio: "Brasília", uf: "DF", logradouro: "praça" },
  { municipio: "São Paulo", uf: "SP", logradouro: "paulista", bairro: "Bela Vista" },
])
  await comparar((c) => c.buscarEndereco(filtro));
console.log(total, "comparações sem divergência. Totais com cache por cliente");
console.table({ CEP1: antes.tamanho, CEP3: depois.tamanho });

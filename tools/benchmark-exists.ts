import { resolve } from "node:path";
import { lerDeltas } from "../src/deltas.js";
import type { criarClienteExists } from "../src/exists.js";

const [arquivo, ...modulos] = Bun.argv.slice(2);
if (!arquivo) throw Error("Informe o índice CEX1 e os módulos a comparar.");
const bin = await Bun.file(arquivo).bytes();
const ceps = new Uint32Array(new DataView(bin.buffer, bin.byteOffset).getUint32(4, true));
lerDeltas(bin.subarray(8), ceps.length, (cep, i) => {
  ceps[i] = cep;
});
let seed = 42;
function sorteio(n: number) {
  seed = (Math.imul(seed, 1664525) + 1013904223) >>> 0;
  return Math.floor((seed / 2 ** 32) * n);
}
const amostra = Array.from({ length: 100000 }, (_, i) => {
  const j = sorteio(ceps.length - 1);
  let n = ceps[j];
  if (i % 2) {
    let k = j;
    while (ceps[k + 1] === ceps[k] + 1) k = sorteio(ceps.length - 1);
    n = ceps[k] + 1;
  }
  return String(n).padStart(8, "0");
});
const mediana = (t: number[]) => t.sort((a, b) => a - b)[Math.floor(t.length / 2)];
for (const caminho of modulos.length ? modulos : ["dist/exists.min.js"]) {
  const criar: typeof criarClienteExists = (await import(resolve(caminho))).criarClienteExists;
  const inicio: number[] = [],
    buscas: number[] = [];
  for (let r = 0; r < 11; r++) {
    const { exists } = criar({ url: "local", fetch: async () => new Response(bin) });
    const t = performance.now();
    await exists(amostra[0]);
    const u = performance.now();
    for (let i = 0; i < amostra.length; i++) {
      if ((await exists(amostra[i])) !== (i % 2 === 0))
        throw Error("Resultado incorreto " + amostra[i]);
    }
    const fim = performance.now();
    if (r >= 2) {
      inicio.push(u - t);
      buscas.push(fim - u);
    }
  }
  console.log(caminho, { primeiraMs: mediana(inicio), consultas100kMs: mediana(buscas) });
}

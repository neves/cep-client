import catalogo from "./municipios.json";
import { type Indice, porBloco } from "../src/formato.js";
import {
  cabecalho,
  type Grupo,
  type Local,
  nacional,
  numeros,
  assinatura,
} from "../src/regional.js";
import type { Bytes } from "../src/remoto.js";
function compactar(v: unknown) {
  return Bun.gzipSync(new TextEncoder().encode(JSON.stringify(v)), { level: 9 }).slice();
}
function delta(d: number) {
  let s = String.fromCharCode(35 + (d & 15));
  while ((d >>>= 4) > 0) s = String.fromCharCode(51 + (d & 15)) + s;
  return s;
}
// Reutiliza os blocos e catálogos físicos do CEP2 sem duplicar os endereços.
export async function regionalizar(
  bin: Bytes,
  municipios: Record<string, number[]> | null = catalogo,
) {
  const view = new DataView(bin.buffer, bin.byteOffset);
  const inicio = view.getUint32(8, true);
  if (view.getUint32(0) !== 0x43455032 || view.getUint32(4, true) !== bin.length)
    throw new Error("Entrada CEP2 inválida.");
  const [sizes, cidades, faixas]: Indice = JSON.parse(
    new TextDecoder().decode(Bun.gunzipSync(bin.subarray(12, inicio))),
  );
  const codigos = cidades.map(([nome, uf]): [] | [number, number] => {
    if (!municipios) return [];
    const chave = nome + " · " + uf;
    const [ibge, ddd] = municipios[chave] ?? [];
    if (!Number.isInteger(ibge) || !Number.isInteger(ddd))
      throw new Error("Códigos ausentes para " + chave);
    return [ibge, ddd];
  });
  const pos = [cabecalho];
  for (const n of sizes) pos.push(pos.at(-1)! + n);
  const diretorio = new DataView(new ArrayBuffer(cabecalho));
  const partes: Bytes[] = [bin.subarray(inicio)];
  let cursor = cabecalho + bin.length - inicio;
  if (pos.at(-1) !== cursor) throw new Error("Tabela CEP2 inválida.");
  function adicionar(v: unknown) {
    const parte = compactar(v);
    partes.push(parte);
    cursor += parte.length;
  }
  const prefixos: Grupo[][] = Array.from({ length: nacional }, () => []);
  const locais = cidades.map(() => ({ total: 0, anterior: 0, deltas: "" }));
  let cep = 0;
  for (const [id, deltas] of faixas) {
    const [nome, uf, a] = cidades[id],
      local = locais[id];
    for (const n of numeros(deltas, cep)) {
      const i = local.total++,
        bloco = a + Math.floor(i / porBloco);
      local.deltas += delta(n - local.anterior);
      local.anterior = n;
      const grupos = prefixos[Math.floor(n / nacional)];
      if (grupos.at(-1)?.[2] !== pos[bloco])
        grupos.push([nome, uf, pos[bloco], sizes[bloco], i % porBloco, "", ...codigos[id]]);
      const grupo = grupos.at(-1)!;
      grupo[5] += delta(grupo[5] ? n - cep : (n % nacional) + 1);
      cep = n;
    }
  }
  const tabela: Local[] = cidades.map(([nome, uf, a, b], i) => {
    const meta = cursor;
    adicionar([sizes.slice(a, cidades[i + 1]?.[2]), locais[i].deltas]);
    return [nome, uf, pos[a], a, b, meta, cursor, ...codigos[i]];
  });
  for (let p = 0; p <= nacional + 1; p++) {
    if (cursor > 0xffffffff) throw new Error("CEP3 excede 4 GiB.");
    diretorio.setUint32(p * 8, assinatura);
    diretorio.setUint32(p * 8 + 4, cursor, true);
    if (p === nacional) adicionar(tabela);
    else if (prefixos[p]?.length) adicionar(prefixos[p]);
  }
  return new Blob([diretorio, ...partes]).bytes();
}

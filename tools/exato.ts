import { source, type Row } from "./ler-cep3.js";
import { blocoExato } from "../src/exato.js";
import assert from "node:assert/strict";

export function gerarRegiao(rows: Row[]) {
  const count = Math.ceil(rows.length / 18);
  const grupos = Array.from({ length: count }, (): Row[] => []);
  for (const row of rows) grupos[blocoExato(row[0], count)].push(row);
  const blocks = grupos.map((g) => {
    const b = Bun.gzipSync(Buffer.from(JSON.stringify(g)), { level: 6 });
    assert(Bun.deepEquals(JSON.parse(new TextDecoder().decode(Bun.gunzipSync(b))), g));
    return b;
  });
  const width = blocks.reduce((w, b) => Math.max(w, b.length + 2), 0);
  assert(width <= 4000 && count <= 65535);
  const file = Buffer.alloc(count * width);
  blocks.forEach((b, i) => {
    file.writeUInt16LE(b.length, i * width);
    file.set(b, i * width + 2);
  });
  return { file, width, count };
}
export async function salvarExatos(bin: Uint8Array<ArrayBuffer>, pasta: string) {
  const hash = new Bun.CryptoHasher("sha256").update(bin).digest("hex").slice(0, 20);
  const base = "exato-" + hash;
  const tabela: [number, number][] = [];
  let rows: Row[] = [],
    bytes = 0,
    total = 0,
    transfer = 0;
  async function salvar() {
    const { file, count, width } = gerarRegiao(rows);
    if (count) await Bun.write(pasta + "/" + base + "/" + tabela.length + ".bin", file);
    tabela.push([count, width]);
    bytes += file.length;
    total += rows.length;
    transfer += rows.length * width;
    rows = [];
  }
  for (const row of source(bin)) {
    while (tabela.length < Math.floor(row[0] / 1e7)) await salvar();
    rows.push(row);
  }
  while (tabela.length < 10) await salvar();
  const config = { url: "./" + base + "/{prefix}.bin", tabela };
  await Bun.write(pasta + "/" + base + "/config.json", JSON.stringify(config));
  console.log({ bytes, mean: transfer / total, max: Math.max(...tabela.map((t) => t[1])), base });
  return config;
}
if (import.meta.main)
  await salvarExatos(await Bun.file(Bun.argv[2]).bytes(), Bun.argv[3] ?? ".tmp");

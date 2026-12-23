import { brotliCompressSync } from "node:zlib";
import { lerDeltas, assinaturaExists } from "../src/deltas.js";

export function gerarExists(original: Uint8Array<ArrayBuffer>) {
  const view = new DataView(original.buffer, original.byteOffset, original.length);
  if (
    original.length < 24 ||
    view.getUint32(0) !== 0x43455031 ||
    view.getUint32(4, true) !== original.length
  )
    throw new Error("CEP1 inválido.");
  const total = view.getUint32(8, true);
  const delta = Bun.gunzipSync(original.subarray(24, 24 + view.getUint32(12, true)));
  lerDeltas(delta, total, () => {});
  const bin = new Uint8Array(8 + delta.length);
  const header = new DataView(bin.buffer);
  header.setUint32(0, assinaturaExists);
  header.setUint32(4, total, true);
  bin.set(delta, 8);
  return bin;
}

export async function salvarExists(original: Uint8Array<ArrayBuffer>, pasta: string) {
  const bin = gerarExists(original);
  const hash = new Bun.CryptoHasher("sha256").update(bin).digest("hex").slice(0, 20);
  const caminho = pasta + "/exists-" + hash + ".bin";
  const br = brotliCompressSync(bin);
  await Bun.write(caminho, bin);
  await Bun.write(caminho + ".br", br);
  console.log(caminho, bin.length, "bytes,", br.length, "bytes Brotli");
}

if (import.meta.main) {
  const [arquivo, pasta = ".tmp"] = Bun.argv.slice(2);
  if (!arquivo) throw new Error("Informe o arquivo CEP1.");
  await salvarExists(await Bun.file(arquivo).bytes(), pasta);
}

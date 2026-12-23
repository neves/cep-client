import { numeros, nacional, type Grupo } from "../src/regional";
import assert from "node:assert/strict";
export type Row = [number, string, string, number, number, string | null, string | null];
export function* source(b: Uint8Array<ArrayBuffer>): Generator<Row> {
  const view = new DataView(b.buffer, b.byteOffset, b.length),
    p = (i: number) => view.getUint32(i * 8 + 4, true);
  const read = (a: number, e: number) =>
    JSON.parse(new TextDecoder().decode(Bun.gunzipSync(b.subarray(a, e))));
  let prev = 0,
    offset = -1,
    rows: [string | null, string | null][] = [];
  for (let i = 0; i < nacional; i++) {
    const a = p(i),
      e = p(i + 1);
    if (a === e) continue;
    for (const [city, uf, x, len, first, d, ibge, ddd] of read(a, e) as Grupo[]) {
      assert(ibge && ddd);
      let j = first;
      if (offset !== x) {
        rows = read(x, x + len);
        offset = x;
      }
      for (const n of numeros(d, i * nacional - 1)) {
        assert(n > prev);
        prev = n;
        const [street, hood] = rows[j++];
        yield [n, city, uf, ibge, ddd, street, hood];
      }
    }
  }
}

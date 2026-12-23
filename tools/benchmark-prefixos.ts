// mise exec -- bun tools/benchmark-prefixos.ts .pages/cep3-<hash>.bin
import assert from "node:assert/strict";
import { brotliCompressSync, brotliDecompressSync } from "node:zlib";
import { assinaturaExists, lerDeltas } from "../src/deltas.js";
import { source, encode, decode, verify, mix, put, type Row } from "./benchmark-range.js";

const path = Bun.argv[2];
if (!path) throw Error("Informe a base CEP3 com IBGE e DDD.");
const rows = Array.from(source(await Bun.file(path).bytes()));
const limit = 4000;

// Mesmo CEX1 do cliente. A posição na lista ordenada identifica o bloco.
// A tabela de 64 em 64 permite achar a posição sem materializar todos os CEPs.
function cex(part: Row[], step: number) {
  const delta: number[] = [],
    first: number[] = [];
  let prev = 0,
    start = 0;
  for (const [i, [key]] of part.entries()) {
    put(delta, key - prev);
    prev = key;
    if (i % step === 0) {
      put(first, key - start);
      start = key;
    }
  }
  const raw = Buffer.alloc(8 + delta.length);
  raw.writeUInt32BE(assinaturaExists);
  raw.writeUInt32LE(part.length, 4);
  raw.set(delta, 8);
  const compressed = brotliCompressSync(raw);
  const data = brotliDecompressSync(compressed);
  assert(data.equals(raw));
  const total = data.readUInt32LE(4);
  const keys = new Uint32Array(Math.ceil(total / 64)),
    positions = new Uint32Array(keys.length);
  let cursor = 8;
  lerDeltas(data.subarray(8), total, (n, i) => {
    assert.equal(n, part[i][0]);
    while (data[cursor++] >= 128) {
      // Avança até o fim do delta.
    }
    if (!(i & 63)) {
      keys[i >>> 6] = n;
      positions[i >>> 6] = cursor;
    }
  });
  function rank(n: number) {
    let lo = 0,
      hi = keys.length;
    while (lo + 1 < hi) {
      const mid = (lo + hi) >>> 1;
      if (keys[mid] <= n) lo = mid;
      else hi = mid;
    }
    let i = lo * 64,
      x = keys[lo],
      p = positions[lo];
    while (x < n && p < data.length && (i & 63) < 63) {
      let shift = 0,
        b;
      do {
        b = data[p++];
        x += (b & 127) << shift;
        shift += 7;
      } while (b >= 128);
      i++;
    }
    return x === n ? i : -1;
  }
  for (let i = 0; i < total; i++) assert.equal(rank(part[i][0]), i);
  return {
    rank,
    bytes: compressed.length,
    ram: raw.length + keys.byteLength * 2,
    directory: brotliCompressSync(Buffer.from(first)).length,
  };
}

type Slot = {
  count: number;
  width: number;
  file: Buffer<ArrayBuffer>;
  resolve: (n: number) => number;
};
function pack(groups: Row[][], resolve: (n: number) => number): Slot {
  const blocks = groups.map((list, i) => {
    assert(list.length <= 255);
    for (const row of list) assert.equal(resolve(row[0]), i);
    const block = encode(list);
    verify(block, list);
    return block;
  });
  const width = blocks.reduce((max, b) => Math.max(max, b.length + 2), 0);
  assert(width <= limit, "bloco com " + width + " bytes");
  const file = Buffer.alloc(width * groups.length);
  blocks.forEach((b, i) => {
    file.writeUInt16LE(b.length, width * i);
    file.set(b, width * i + 2);
  });
  return { count: groups.length, width, file, resolve };
}
function sorted(part: Row[], step: number, rank: (n: number) => number) {
  const groups: Row[][] = [];
  for (let i = 0; i < part.length; i += step) groups.push(part.slice(i, i + step));
  return pack(groups, (n) => Math.floor(rank(n) / step));
}
function hashed(part: Row[], density: number) {
  const count = Math.ceil(part.length / density);
  const groups = Array.from({ length: count }, (): Row[] => []);
  const resolve = (n: number) => (count ? mix(n, 0) % count : -1);
  for (const row of part) groups[resolve(row[0])].push(row);
  return pack(groups, resolve);
}

// Dois inteiros de 16 bits por prefixo. Zero indica prefixo vazio.
// O nome do arquivo deriva do prefixo, inclusive os zeros à esquerda.
function route(table: DataView, n: number) {
  const prefix = Math.floor((n * (table.byteLength / 4)) / 1e8);
  const count = table.getUint16(4 * prefix, true);
  if (!count) return null;
  const width = table.getUint16(4 * prefix + 2, true);
  const offset = (mix(n, 0) % count) * width;
  return { prefix, offset, width };
}

function routingTable(layout: Slot[], parts: Row[][]) {
  const table = new DataView(new ArrayBuffer(layout.length * 4));
  for (const [i, { count, width, resolve }] of layout.entries()) {
    assert(count <= 65535 && width <= limit);
    table.setUint16(4 * i, count, true);
    table.setUint16(4 * i + 2, width, true);
    if (!count) assert.equal(route(table, i * (1e8 / layout.length)), null);
    for (const [key] of parts[i]) {
      const result = route(table, key);
      assert(
        result &&
          result.prefix === i &&
          result.width === width &&
          result.offset === resolve(key) * width,
      );
    }
  }
  return table;
}
async function check(parts: Row[][], layout: Slot[], table?: DataView) {
  let requests = 0;
  const server = Bun.serve({
    hostname: "127.0.0.1",
    port: 0,
    fetch(req) {
      const { file } = layout[Number(new URL(req.url).pathname.slice(1))];
      const [, a, z] = /^bytes=(\d+)-(\d+)$/.exec(req.headers.get("Range")!)!;
      return new Response(file.subarray(+a, +z + 1), {
        status: 206,
        headers: { "Content-Range": "bytes " + a + "-" + z + "/" + file.length },
      });
    },
  });
  try {
    for (const [prefix, part] of parts.entries()) {
      if (!part.length) continue;

      const samples = Math.ceil(1000 / parts.length);
      for (let k = 0; k < samples; k++) {
        const j = Math.floor((k * (part.length - 1)) / (samples - 1));
        for (const n of [part[j][0], part[j][0] + 1]) {
          const hit = n === part[j][0];
          if (
            !hit &&
            (n === part[j + 1]?.[0] || n >= 1e8 || Math.floor((n * parts.length) / 1e8) !== prefix)
          )
            continue;
          const target = table
            ? route(table, n)
            : {
                prefix,
                width: layout[prefix].width,
                offset: layout[prefix].resolve(n) * layout[prefix].width,
              };
          if (!target || target.offset < 0) {
            assert(!hit);
            continue;
          }
          const { offset: a, width } = target;
          const res = await fetch(new URL(String(target.prefix), server.url), {
            headers: { Range: "bytes=" + a + "-" + (a + width - 1) },
          });
          requests++;
          assert.equal(res.status, 206);
          const body = Buffer.from(await res.arrayBuffer());
          assert.equal(body.length, width);
          const row = decode(body.subarray(2, 2 + body.readUInt16LE())).find((r) => r[0] === n);
          assert.deepEqual(row, hit ? part[j] : undefined);
        }
      }
    }
  } finally {
    server.stop(true);
  }
  return requests;
}

for (const num of Bun.argv.length > 3 ? Bun.argv.slice(3).map(Number) : [1, 10, 100]) {
  assert([1, 10, 100].includes(num));
  const parts = Array.from({ length: num }, (): Row[] => []);
  for (const row of rows) parts[Math.floor((row[0] * num) / 1e8)].push(row);
  const indices = parts.map((p) =>
    p.length ? cex(p, 224) : { bytes: 0, ram: 0, directory: 0, rank: () => -1 },
  );
  function stats(values: number[]) {
    const sum = values.reduce((a, b) => a + b, 0),
      mean = Math.round(values.reduce((s, v, i) => s + v * parts[i].length, 0) / rows.length);
    return { sum, mean, max: Math.max(...values) };
  }
  console.log({
    num,
    files: parts.filter((p) => p.length).length,
    cex: stats(indices.map((i) => i.bytes)),
    ram: stats(indices.map((i) => i.ram)),
    directory: stats(indices.map((i) => i.directory)),
  });
  for (const step of num === 1 ? [48, 224, -72] : num === 10 ? [224, -72] : [224, -72, -24]) {
    const layout = parts.map((p, i) =>
      step > 0 ? sorted(p, step, indices[i].rank) : hashed(p, -step),
    );
    const table = step < 0 ? routingTable(layout, parts) : undefined;
    const requests = await check(parts, layout, table);
    const { mean, max } = stats(layout.map((b) => b.width));
    assert(layout.every((x) => x.count < 65536));
    console.log({
      num,
      mode: step > 0 ? "CEX" : "hash",
      group: Math.abs(step),
      routingBytes: table?.byteLength ?? 0,
      server: layout.reduce((s, b) => s + b.file.length, 0),
      mean,
      max,
      requests,
    });
  }
}

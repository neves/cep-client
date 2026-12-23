// mise exec -- bun tools/benchmark-range.ts .pages/cep3-<hash>.bin
// Compara arquivos somente para consulta exata. Reconstrói as páginas em
// memória e mede o índice serializado separadamente do corpo de cada 206.
import {source,type Row} from "./ler-cep3.js";
export {source,type Row};
import assert from "node:assert/strict";
export function put(arr: number[], n: number) {
  while (n >= 128) {
    arr.push(128 | (n & 127));
    n >>>= 7;
  }
  arr.push(n);
}
function field(s: string | null) {
  return (s ?? "\x01") + "\x00";
}
export function encode(rows: Row[]) {
  let last = 0,
    city = 0,
    hood: string | null | undefined,
    street = "",
    neighborhood = "",
    cities = "";
  const hdr: number[] = [rows.length];
  for (const [cep, nome, uf, ibge, ddd, rua, bairro] of rows) {
    put(hdr, cep - last);
    last = cep;
    if (city !== ibge) {
      cities += uf + String(ibge) + String(ddd) + field(nome);
      city = ibge;
    } else cities += "\x00";
    neighborhood += hood === bairro ? "\x02" : field(bairro);
    hood = bairro;
    street += field(rua);
  }
  return Bun.deflateSync(
    Buffer.concat([Uint8Array.from(hdr), Buffer.from(cities + neighborhood + street)]),
    { level: 6 },
  );
}
export function decode(data: Uint8Array<ArrayBuffer>): Row[] {
  const raw = Bun.inflateSync(data);
  const keys: number[] = [];
  let i = 1,
    n = 0;
  for (let j = 0; j < raw[0]; j++) {
    let shift = 0,
      b;
    do {
      b = raw[i++];
      n += (b & 127) << shift;
      shift += 7;
    } while (b >= 128);
    keys.push(n);
  }
  const txt = new TextDecoder().decode(raw.subarray(i));
  let pos = 0;
  function next() {
    const end = txt.indexOf("\x00", pos);
    assert(end >= 0);
    const s = txt.slice(pos, end);
    pos = end + 1;
    return s === "\x01" ? null : s;
  }
  let city = "",
    uf = "",
    ibge = 0,
    ddd = 0,
    hood: string | null = null;
  const rows = keys.map((cep): Row => {
    if (txt[pos] === "\x00") pos++;
    else {
      uf = txt.slice(pos, pos + 2);
      ibge = +txt.slice(pos + 2, pos + 9);
      ddd = +txt.slice(pos + 9, pos + 11);
      pos += 11;
      city = next()!;
    }
    return [cep, city, uf, ibge, ddd, null, null];
  });
  for (const row of rows) {
    if (txt[pos] === "\x02") pos++;
    else hood = next();
    row[6] = hood;
  }
  for (const row of rows) row[5] = next();
  assert.equal(pos, txt.length);
  return rows;
}
export function verify(data: Uint8Array<ArrayBuffer>, rows: Row[]) {
  if (!Bun.deepEquals(decode(data), rows)) throw Error("Falha no bloco " + rows[0][0]);
}

// Hash perfeito mínimo em camadas. Cada nível reserva os bits sem colisões.
// O número de bits anteriores ao bit escolhido é a posição densa da chave.
export function mix(cep: number, level: number) {
  let h = cep + Math.imul(level + 1, 0x9e3779b9);
  h = Math.imul(h ^ (h >>> 16), 0x7feb352d);
  h = Math.imul(h ^ (h >>> 15), 0x846ca68b);
  return (h ^ (h >>> 16)) >>> 0;
}
function pop(n: number) {
  n -= (n >>> 1) & 0x55555555;
  n = (n & 0x33333333) + ((n >>> 2) & 0x33333333);
  return (((n + (n >>> 4)) & 0x0f0f0f0f) * 0x01010101) >>> 24;
}
function mph(rows: Row[]) {
  const levels: Uint32Array[] = [];
  let rest = Uint32Array.from(rows, (r) => r[0]);
  while (rest.length) {
    const bits = new Uint32Array(Math.ceil((rest.length * 2) / 32)),
      collisions = new Uint32Array(bits.length);
    const index = (n: number) => mix(n, levels.length) % (32 * bits.length);
    for (const n of rest) {
      const p = index(n),
        w = p >>> 5,
        mask = 1 << (p & 31);
      collisions[w] |= bits[w] & mask;
      bits[w] |= mask;
    }
    for (let j = 0; j < bits.length; j++) bits[j] &= ~collisions[j];
    rest = rest.filter((n) => {
      const p = index(n);
      return !(bits[p >>> 5] & (1 << (p & 31)));
    });
    levels.push(bits);
    assert(levels.length < 64);
  }
  let rank = 0;
  const ranks = levels.map((bits) =>
    bits.map((word) => {
      const prev = rank;
      rank += pop(word);
      return prev;
    }),
  );
  assert.equal(rank, rows.length);
  function slot(n: number) {
    for (let l = 0; l < levels.length; l++) {
      const bits = levels[l],
        p = mix(n, l) % (32 * bits.length),
        w = p >>> 5,
        mask = 1 << (p & 31);
      if (bits[w] & mask) return ranks[l][w] + pop(bits[w] & (mask - 1));
    }
    return -1;
  }
  // O cliente reconstrói os ranks depois de carregar os vetores de bits.
  const data = Buffer.concat([
    new Uint8Array(new Uint32Array([levels.length, ...levels.map((a) => a.length)]).buffer),
    ...levels.map((a) => new Uint8Array(a.buffer)),
  ]);
  return { slot, data };
}
type Page = { key: number; start: number; end: number };
function directory(pages: Page[], end: number) {
  const bytes: number[] = [];
  let x = 0,
    y = 0;
  for (const { key, start } of pages) {
    put(bytes, key - x);
    put(bytes, start - y);
    x = key;
    y = start;
  }
  put(bytes, end - y);
  return Buffer.from(bytes);
}
function predecessor<T extends { key: number }>(pages: T[], n: number) {
  let a = 0,
    b = pages.length;
  while (a + 1 < b) {
    const m = (a + b) >>> 1;
    if (pages[m].key <= n) a = m;
    else b = m;
  }
  return pages[a];
}
const windowSize = 999,
  scale = 256;
const magic = Buffer.from("RNG1");
// A reta prevê o início da janela. Para cada CEP da página, o início
// válido está no intervalo [fim - janela, início da página].
function train(pages: Page[], rows: Row[]) {
  type Segment = { key: number; start: number; slope: number };
  const model: Segment[] = [];
  let low = 0,
    high = 0,
    current: Segment | undefined;
  let i = 0;
  for (const [j, page] of pages.entries()) {
    const min = page.end - windowSize,
      max = page.start;
    while (i < rows.length && rows[i][0] < (pages[j + 1]?.key ?? 1e8)) {
      const key = rows[i++][0];
      if (current) {
        const dx = key - current.key;
        const a = Math.max(low, Math.ceil(((min - current.start) * scale) / dx));
        const b = Math.min(high, Math.floor(((max - current.start) * scale) / dx));
        if (a <= b) {
          low = a;
          high = b;
          current.slope = low;
          continue;
        }
      }
      current = { key, start: Math.floor((min + max) / 2), slope: 0 };
      low = 0;
      high = Infinity;
      model.push(current);
    }
  }
  const bytes: number[] = [];
  let x = 0,
    y = -windowSize;
  for (const s of model) {
    put(bytes, s.key - x);
    put(bytes, s.start - y);
    put(bytes, s.slope);
    x = s.key;
    y = s.start;
  }
  return {
    data: Buffer.from(bytes),
    segments: model.length,
    predict(n: number) {
      const s = predecessor(model, n);
      return s.start + Math.floor(((n - s.key) * s.slope) / scale);
    },
  };
}
export type Range = [number, number];
export type Layout = {
  name: string;
  file: Buffer<ArrayBuffer>;
  meta: Buffer<ArrayBuffer>;
  range: (n: number) => Range;
  framed?: boolean;
};
function ordered(rows: Row[], size: number): Layout[] {
  const pages: Page[] = [],
    parts: Buffer[] = [];
  let offset = 0;
  function append(group: Row[]) {
    const data = encode(group);
    if (data.length + 10 > windowSize) {
      assert(group.length > 1);
      const m = group.length >>> 1;
      append(group.slice(0, m));
      append(group.slice(m));
      return;
    }
    verify(data, group);
    const header = Buffer.alloc(10);
    header.set(magic);
    header.writeUInt16LE(data.length, 4);
    header.writeUInt32LE(group[0][0], 6);
    const end = offset + 10 + data.length;
    pages.push({ key: group[0][0], start: offset, end });
    parts.push(header, Buffer.from(data));
    offset = end;
  }
  for (let i = 0; i < rows.length; i += size) append(rows.slice(i, i + size));
  const file = Buffer.concat(parts);
  // O marcador de sincronização não pode ocorrer nos dados comprimidos.
  for (const page of pages)
    assert.equal(file.indexOf(magic, page.start + 1), page.end === file.length ? -1 : page.end);
  const model = train(pages, rows);
  const exact: Layout = {
    name: "diretório-" + size,
    file,
    meta: directory(pages, file.length),
    framed: true,
    range(n) {
      const { start, end } = predecessor(pages, n);
      return [start, end];
    },
  };
  const learned: Layout = {
    name: "linear-" + size,
    file,
    meta: model.data,
    framed: true,
    range(n) {
      const a = Math.max(0, Math.min(file.length - windowSize, model.predict(n)));
      return [a, a + windowSize];
    },
  };
  for (const [cep] of rows) {
    const [a, b] = learned.range(cep),
      [x, y] = exact.range(cep);
    assert(a <= x && y <= b);
  }
  console.log({ pages: pages.length, segments: model.segments });
  return [learned, exact];
}
function hashed(rows: Row[], prefix: boolean): Layout {
  const keys: Row[] = [],
    boundaries: number[] = [];
  if (prefix) {
    for (let i = 0; i < rows.length; i++) {
      const key = Math.floor(rows[i][0] / 100);
      if (key !== keys.at(-1)?.[0]) {
        keys.push([key, "", "", 0, 0, null, null]);
        boundaries.push(i);
      }
    }
    boundaries.push(rows.length);
  }
  const src = prefix ? keys : rows;
  const { slot, data } = mph(src);
  const order = new Uint32Array(src.length);
  for (let i = 0; i < src.length; i++) {
    const id = slot(src[i][0]);
    assert(id >= 0 && id < src.length && !order[id]);
    order[id] = i + 1;
  }
  const group = prefix ? 1 : 20;
  const parts: Buffer[] = [],
    offsets = [0],
    lengths: number[] = [];
  for (let i = 0; i < order.length; i += group) {
    const j = order[i] - 1;
    const list = prefix
      ? rows.slice(boundaries[j], boundaries[j + 1])
      : Array.from(order.subarray(i, i + group), (k) => rows[k - 1]).sort((a, b) => a[0] - b[0]);
    const block = encode(list);
    // Uma página de prefixo grande usa duas faixas de sufixos, 00–49 e 50–99.
    // Zero é reservado como marcador de divisão na lista de comprimentos.
    const split = prefix && block.length > windowSize;
    const groups = split
      ? [list.filter((r) => r[0] % 100 < 50), list.filter((r) => r[0] % 100 >= 50)]
      : [list];
    if (split) put(lengths, 0);
    for (const group of groups) {
      const data = split ? encode(group) : block;
      verify(data, group);
      parts.push(Buffer.from(data));
      offsets.push(offsets.at(-1)! + data.length);
      put(lengths, data.length);
    }
    if (prefix && !split) offsets.push(offsets.at(-1)!);
  }
  return {
    name: prefix ? "hash-prefixo" : "hash-cep",
    file: Buffer.concat(parts),
    meta: Buffer.concat([data, Buffer.from(lengths)]),
    range(n) {
      const id = slot(prefix ? Math.floor(n / 100) : n);
      if (id < 0) return [0, 0];
      const i = Math.floor(id / group);
      if (!prefix) return [offsets[i], offsets[i + 1]];
      const from = offsets[2 * i],
        mid = offsets[2 * i + 1],
        end = offsets[2 * i + 2];
      return mid === end || n % 100 < 50 ? [from, mid] : [mid, end];
    },
  };
}
function lookup(buf: Buffer<ArrayBuffer>, n: number, framed = false) {
  if (!buf.length) return null;
  if (framed) {
    let a = buf.indexOf(magic),
      pos = -1;
    while (a >= 0 && a + 10 <= buf.length && buf.readUInt32LE(a + 6) <= n) {
      pos = a;
      a = buf.indexOf(magic, a + 10);
    }
    if (pos < 0) return null;
    const end = pos + 10 + buf.readUInt16LE(pos + 4);
    if (end > buf.length) return null;
    buf = buf.subarray(pos + 10, end);
  }
  return decode(buf).find((r) => r[0] === n) ?? null;
}
export async function run(layout: Layout, rows: Row[]) {
  const { name, file, meta, range, framed } = layout;
  const lengths = new Uint32Array(rows.length);
  let total = 0,
    over = 0;
  for (let i = 0; i < rows.length; i++) {
    const [a, b] = range(rows[i][0]);
    assert(a >= 0 && b > a && b <= file.length);
    lengths[i] = b - a;
    total += b - a;
    if (b - a >= 1000) over++;
  }
  lengths.sort();
  const compressed = Bun.gzipSync(meta, { level: 9 });
  console.log(name, {
    bytes: file.length,
    index: meta.length,
    gzip: compressed.length,
    mean: Math.round(total / rows.length),
    p95: lengths[Math.floor(0.95 * rows.length)],
    max: lengths.at(-1),
    over,
  });
  const server = Bun.serve({
    hostname: "127.0.0.1",
    port: 0,
    fetch(req) {
      const [, start, end] = /^bytes=(\d+)-(\d+)$/.exec(req.headers.get("Range")!)!;
      return new Response(file.subarray(+start, +end + 1), {
        status: 206,
        headers: { "Content-Range": "bytes " + start + "-" + end + "/" + file.length },
      });
    },
  });
  let requests = 0;
  try {
    for (let i = 0; i < 1000; i++) {
      const j = Math.floor((i * (rows.length - 1)) / 999);
      const hit = rows[j];
      for (const n of [hit[0], hit[0] + 1]) {
        if (n !== hit[0] && n === rows[j + 1]?.[0]) continue;
        const [a, b] = range(n);
        if (a === b) {
          assert(n !== hit[0]);
          continue;
        }
        const res = await fetch(server.url, { headers: { Range: "bytes=" + a + "-" + (b - 1) } });
        assert.equal(res.status, 206);
        requests++;
        const payload = Buffer.from(await res.arrayBuffer());
        assert.equal(payload.length, b - a);
        assert.deepEqual(lookup(payload, n, framed), n === hit[0] ? hit : null);
      }
    }
  } finally {
    server.stop(true);
  }
  console.log({ requests });
}
if (import.meta.main) {
  const path = Bun.argv[2];
  if (!path) throw Error("Informe a base CEP3 com IBGE e DDD.");
  const rows = Array.from(source(await Bun.file(path).bytes()));
  console.log({ ceps: rows.length });
  for (const size of [48, 24]) {
    for (const layout of ordered(rows, size)) await run(layout, rows);
  }
  for (const prefix of [true, false]) await run(hashed(rows, prefix), rows);
}

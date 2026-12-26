export interface EnderecoRange {
  cep: string;
  municipio: string;
  uf: string;
  codigoIbge: number;
  ddd: number | null;
  siafi: number | null;
  logradouro: string | null;
  bairro: string | null;
  complemento: string | null;
  localidade: string | null;
  unidade: string | null;
  tipoLogradouro: string | null;
  categoria: "logradouro" | "localidade" | "rural" | "unidade" | null;
  latitude: number | null;
  longitude: number | null;
}

export interface OpcoesRange {
  url: string | URL;
  fetch?: (url: string, init: RequestInit) => Promise<Response>;
}

const categorias = [null, "logradouro", "localidade", "rural", "unidade"] as const;
const decoder = new TextDecoder("utf-8", { fatal: true, ignoreBOM: true });

/** Consulta exata, uma página do arquivo range-v1 por chamada. */
export function criarClienteRange({ url, fetch: obter = fetch }: OpcoesRange) {
  return {
    async buscarCep(cep: string): Promise<EnderecoRange | null> {
      if (typeof cep !== "string" || !/^\d{5}-?\d{3}$/.test(cep)) throw TypeError("CEP inválido");
      cep = cep.replace("-", "");
      // O resto da permutação identifica a página, o quociente identifica o registro.
      let h = +cep + 700000000;
      h = Math.imul(h ^ (h >>> 16), 0x7feb352d);
      h = Math.imul(h ^ (h >>> 15), 0x846ca68b);
      h = (h ^ (h >>> 16)) >>> 0;
      const start = (h % 250000) * 1024;
      const range = start + "-" + (start + 1023);
      const r = await obter(String(url), {
        headers: { Range: "bytes=" + range },
        redirect: "error",
      });
      if (r.status !== 206 || r.headers.get("Content-Range") !== "bytes " + range + "/256000000") {
        await r.body?.cancel();
        throw Error("Range inválido");
      }
      const v = new DataView(await r.arrayBuffer());
      const u = (i: number) => v.getUint16(i, true);
      const b = (i: number) => v.getUint8(i);
      const n = u(0);
      if (v.byteLength !== 1024 || n < 23 || n > 1024 || b(3) !== 1 || b(4) > 1)
        throw Error("Página inválida");
      let p = 23,
        id = -1,
        j = 0;
      for (let i = 0; i < b(2); i++) {
        if (u(p) === Math.floor(h / 250000)) {
          id = i;
          j = p;
        }
        p += b(p + 5) & 128 ? 13 : 9;
      }
      if (p > n || (p === n) !== (b(2) === 0)) throw Error("Tamanho inválido");
      if (id < 0) return null;

      // A maior parte das páginas cabe sem gzip. Ausências nem precisam ler o texto.
      const data = new Uint8Array(v.buffer, p, n - p);
      const raw = b(4)
        ? await new Response(
            new Blob([data]).stream().pipeThrough(new DecompressionStream("gzip")),
          ).arrayBuffer()
        : data;
      const linhas = decoder.decode(raw).split("\0");
      if (linhas.length !== b(2)) throw Error("Página inválida");
      const [municipio, uf, logradouro, bairro, complemento, localidade, unidade, tipo] =
        linhas[id].split("\x1f");
      const d = b(j + 5),
        flags = b(j + 8),
        k = flags & 31;
      const categoria = categorias[flags >> 5];
      if (
        !municipio ||
        !uf ||
        categoria === undefined ||
        (k === 31 ? !tipo : k && logradouro?.[k] !== " ")
      )
        throw Error("Registro inválido");
      const origin = v.getUint32(5, true),
        step = (origin >>> 25) + 1;
      return {
        cep,
        municipio,
        uf,
        codigoIbge: u(j + 2) + 65536 * b(j + 4),
        ddd: d & 127 || null,
        siafi: u(j + 6) === 65535 ? null : u(j + 6),
        logradouro: logradouro || null,
        bairro: bairro || null,
        complemento: complemento || null,
        localidade: localidade || null,
        unidade: unidade || null,
        tipoLogradouro: k === 31 ? tipo : k ? logradouro.slice(0, k) : null,
        categoria,
        latitude: d & 128 ? (((origin & 4095) - 3400) * 1000 + u(j + 9) * step) / 100000 : null,
        longitude:
          d & 128 ? ((((origin >>> 12) & 8191) - 7400) * 1000 + u(j + 11) * step) / 100000 : null,
      };
    },
  };
}

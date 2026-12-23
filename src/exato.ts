import { cache } from "./comum.js";
import { abrirRemoto, descompactar } from "./remoto.js";
import type { Endereco, OpcoesCep } from "./index.js";

export function blocoExato(cep: number, count: number) {
  let h = cep + 0x9e3779b9;
  h = Math.imul(h ^ (h >>> 16), 0x7feb352d);
  h = Math.imul(h ^ (h >>> 15), 0x846ca68b);
  return ((h ^ (h >>> 16)) >>> 0) % count;
}
export function abrirExato(config: NonNullable<OpcoesCep["regionais"]>, fetch: OpcoesCep["fetch"]) {
  const { url, tabela } = config;
  if (!url.includes("{prefix}") || tabela.length !== 10)
    throw Error("Configuração regional inválida");
  const arquivos = tabela.map(([count, width], i) => {
    if (
      !Number.isInteger(count) ||
      count < 0 ||
      count > 65535 ||
      !Number.isInteger(width) ||
      width < 0 ||
      width > 4000 ||
      !!count !== !!width
    )
      throw Error("Tabela regional inválida");
    return {
      count,
      width,
      remoto: abrirRemoto({ url: url.replace("{prefix}", String(i)), fetch }),
    };
  });
  const cacheBlocos = cache<Endereco[]>(128);
  return async (cep: string) => {
    const { count, width, remoto } = arquivos[+cep[0]];
    if (!count) return null;
    const start = blocoExato(+cep, count) * width;
    const rows = await cacheBlocos(cep[0] + "-" + start, async () => {
      const bytes = await remoto.ler(start, start + width);
      const len = bytes[0] + 256 * bytes[1];
      if (remoto.tamanho !== width * count || !len || len + 2 > width)
        throw Error("Bloco regional inválido");
      const data = await descompactar(bytes.subarray(2, len + 2)).json();
      if (!Array.isArray(data)) throw Error("Dados regionais inválidos");
      return data.map(([n, municipio, uf, codigoIbge, ddd, logradouro, bairro]) => ({
        cep: String(n).padStart(8, "0"),
        municipio,
        uf,
        codigoIbge,
        ddd,
        logradouro,
        bairro,
      }));
    });
    return rows.find((r) => r.cep === cep) ?? null;
  };
}

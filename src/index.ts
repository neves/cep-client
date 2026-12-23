import { abrirExato } from "./exato.js";
export { criarClienteExists } from "./exists.js";
import { cache, normalizar, validarLimite } from "./comum.js";
import { abrirEnderecos, inteiro, pesquisar, textoValido } from "./enderecos.js";
import { type Linha, linhaValida, porBloco } from "./formato.js";

import {
  assinatura,
  cabecalho,
  type Grupo,
  type Local,
  nacional,
  numeros,
  verificar,
} from "./regional.js";
import { abrirRemoto, descompactar } from "./remoto.js";
export interface OpcoesCep {
  regionais?: { url: string; tabela: readonly (readonly number[])[] };
  /** URL do arquivo de CEP. Também aceita caminhos relativos à página. */
  url: string | URL;
  /** Permite personalizar o transporte HTTP. */
  fetch?: (url: string, init: RequestInit) => Promise<Response>;
}

export interface Municipio {
  municipio: string;
  uf: string;
  codigoIbge?: number;
  ddd?: number;
}

function dadosMunicipio(
  municipio: string,
  uf: string,
  codigoIbge?: number,
  ddd?: number,
): Municipio {
  if (codigoIbge === undefined && ddd === undefined) return { municipio, uf };
  verificar(
    Number.isInteger(codigoIbge) &&
      Number.isInteger(ddd) &&
      codigoIbge! >= 1000000 &&
      codigoIbge! <= 9999999 &&
      ddd! >= 10 &&
      ddd! <= 99,
  );
  return { municipio, uf, codigoIbge, ddd };
}

export interface SugestaoCep extends Municipio {
  /** Oito dígitos, preservando zeros à esquerda. */
  cep: string;
}

export interface Endereco extends SugestaoCep {
  logradouro: string | null;
  bairro: string | null;
}

export interface FiltroEndereco extends Municipio {
  logradouro: string;
  bairro?: string;
  limite?: number;
}

export interface ClienteCep {
  buscarCep(cep: string): Promise<Endereco | null>;
  sugerirCeps(prefixo: string, limite?: number): Promise<SugestaoCep[]>;
  buscarMunicipios(prefixo: string, limite?: number): Promise<Municipio[]>;
  listarBairros(cidade: Municipio): Promise<string[]>;
  buscarEndereco(filtro: FiltroEndereco): Promise<Endereco[]>;
}

export function criarClienteCep({ url, fetch, regionais }: OpcoesCep): ClienteCep {
  url = String(url).trim();
  if (!url) throw new TypeError("URL inválida");
  const remoto = abrirRemoto({ url, fetch });
  const exato = regionais ? abrirExato(regionais, fetch) : undefined;
  type Segmento = [Municipio, number, number, number, number[]];
  const regioes = cache<Segmento[]>(128),
    blocos = cache<Linha[]>(128);
  const tabela = cache<{ local: Local; nome: string; chave: string }[]>(1),
    locais = cache<Awaited<ReturnType<typeof abrir>>>(8);
  async function json(a: number, b: number) {
    verificar(inteiro(a) && inteiro(b) && a >= cabecalho && a < b && b <= remoto.tamanho!);
    return descompactar(await remoto.ler(a, b)).json();
  }
  // Duas entradas vizinhas dão os limites e confirmam a versão sem outro pedido.
  async function diretorio(de: number, ate: number) {
    const bytes = await remoto.ler(de * 8, (ate + 1) * 8);
    const view = new DataView(bytes.buffer, bytes.byteOffset);
    const pos: number[] = [];
    for (let i = 0; i < bytes.length; i += 8) {
      const p = view.getUint32(i + 4, true);
      verificar(
        view.getUint32(i) === assinatura && p >= (pos.at(-1) ?? cabecalho) && p <= remoto.tamanho!,
      );
      pos.push(p);
    }
    return pos;
  }
  function municipios() {
    return tabela("", async () => {
      const [a, b] = await diretorio(nacional, nacional + 1);
      verificar(b === remoto.tamanho);
      const lista: Local[] = await json(a, b);
      verificar(Array.isArray(lista) && lista.every(([m, u]) => textoValido(m) && textoValido(u)));
      return lista.map((local) => {
        const nome = local[0] + " · " + local[1];
        return { local, nome, chave: normalizar(nome) };
      });
    });
  }
  async function abrir([municipio, uf, offset, a, b, meta, fim, ibge, ddd]: Local) {
    const [sizes, deltas]: [number[], string] = await json(meta, fim);
    const pos: number[] = [];
    verificar(inteiro(a, 0) && inteiro(b) && a < b && b < a + sizes.length && offset >= cabecalho);
    pos[a] = offset;
    for (const n of sizes) {
      verificar(inteiro(n));
      pos.push(pos.at(-1)! + n);
    }
    verificar(pos.at(-1)! <= meta);
    const ceps = Array.from(numeros(deltas, 0));
    verificar(Math.ceil(ceps.length / porBloco) === b - a);
    return {
      m: { dados: dadosMunicipio(municipio, uf, ibge, ddd), a, b, fim: pos.length - 1, ceps },
      api: abrirEnderecos(remoto, pos, verificar),
    };
  }
  async function cidade({ municipio, uf }: Municipio) {
    const nome = municipio.trim() + " · " + uf.trim().toUpperCase(),
      q = normalizar(nome);
    const lista = await municipios();
    const c = lista.find((m) => m.nome === nome) ?? lista.find((m) => m.chave === q);
    if (c) return locais(String(c.local[2]), () => abrir(c.local));
  }
  function consultar(texto: string, limite: 0): Promise<Endereco[]>;
  function consultar(texto: string, limite: number): Promise<SugestaoCep[]>;
  async function consultar(texto: string, limite: number) {
    if (
      !textoValido(texto) ||
      !(limite ? /^(?:\d{1,5}|\d{5}-?\d{0,3})$/ : /^\d{5}-?\d{3}$/).test(texto)
    )
      throw new TypeError("CEP inválido");
    const q = texto.replace("-", ""),
      min = +q.padEnd(8, "0"),
      max = +q.padEnd(8, "9");
    const de = Math.floor(min / nacional),
      ate = Math.floor(max / nacional) + 1;
    const lista: SugestaoCep[] = [];
    const pos = ate - de > 1 ? await diretorio(de, ate) : undefined;
    for (let p = de; p < ate; p++) {
      if (pos && pos[p - de] === pos[p - de + 1]) continue;
      const grupos = await regioes(String(p), async () => {
        const [a, b] = pos ? [pos[p - de], pos[p - de + 1]] : await diretorio(p, p + 1);
        if (a === b) return [];
        const dados: Grupo[] = await json(a, b);
        verificar(
          Array.isArray(dados) &&
            dados.every(
              ([m, u, x, n, i, d]) =>
                textoValido(m) &&
                textoValido(u) &&
                inteiro(x) &&
                inteiro(n) &&
                inteiro(i, 0) &&
                textoValido(d),
            ),
        );
        return dados.map(([m, u, x, n, i, d, ibge, ddd]): Segmento => {
          const ceps = Array.from(numeros(d, p * nacional - 1));
          verificar(
            ceps.length > 0 && ceps.at(-1)! < (p + 1) * nacional && i + ceps.length <= porBloco,
          );
          return [dadosMunicipio(m, u, ibge, ddd), x, n, i, ceps];
        });
      });
      for (const [cidade, x, n, linha, ceps] of grupos) {
        let i = linha;
        for (const numero of ceps) {
          if (numero > max) return lista;
          if (numero >= min) {
            const item = { ...cidade, cep: String(numero).padStart(8, "0") };
            if (!limite) {
              const rows = await blocos(String(x), async () => {
                const r: Linha[] = await json(x, x + n);
                verificar(Array.isArray(r) && r.every((linha) => linhaValida(linha)));
                return r;
              });
              verificar(i < rows.length);
              const [logradouro, bairro] = rows[i];
              return [{ ...item, logradouro, bairro }];
            }
            lista.push(item);
            if (lista.length === limite) return lista;
          }
          i++;
        }
      }
    }
    return lista;
  }
  return {
    async buscarCep(cep) {
      if (exato && typeof cep === "string" && /^\d{5}-?\d{3}$/.test(cep))
        return exato(cep.replace("-", ""));
      return (await consultar(cep, 0))[0] ?? null;
    },
    async sugerirCeps(prefixo, limite = 8) {
      validarLimite(limite);
      return consultar(prefixo, limite);
    },
    async buscarMunicipios(prefixo, limite = 8) {
      validarLimite(limite);
      const q = normalizar(prefixo);
      if (!q) return [];
      return (await municipios())
        .filter((m) => m.chave.startsWith(q))
        .slice(0, limite)
        .map(({ local }) => dadosMunicipio(local[0], local[1], local[7], local[8]));
    },
    async listarBairros(c) {
      const local = await cidade(c);
      return local ? (await local.api.rotas(local.m)).map(([nome]) => nome) : [];
    },
    async buscarEndereco(f) {
      const { limite = 8, bairro, logradouro } = f;
      validarLimite(limite);
      const q = normalizar(logradouro);
      if (!q) return [];
      const local = await cidade(f);
      return local ? pesquisar(local.api, local.m, q, bairro, limite) : [];
    },
  };
}

import { abrirBlocos, type Registro } from "./blocos.js";
import { carregarIndice, type Municipio, porBloco } from "./indice.js";
import { abrirRemoto, type OpcoesCep } from "./remoto.js";

export type { Municipio, OpcoesCep };

export interface SugestaoCep extends Municipio {
  /** Oito dígitos, preservando zeros à esquerda. */
  cep: string;
}

export interface Endereco extends SugestaoCep {
  logradouro: string | null;
  bairro: string | null;
  complemento: string | null;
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

function normalizar(texto: string) {
  return texto
    .normalize("NFD")
    .replace(/\p{M}/gu, "")
    .toLowerCase()
    .replace(/[^a-z0-9]+/g, " ")
    .trim();
}

function validarLimite(limite: number) {
  if (!Number.isSafeInteger(limite) || limite < 1)
    throw new RangeError("Use um limite inteiro positivo.");
}

function sugestao({ municipio, uf }: Municipio, cep: number): SugestaoCep {
  return { municipio, uf, cep: String(cep).padStart(8, "0") };
}

function endereco(cidade: Municipio, { cep, linha }: Registro): Endereco {
  const [logradouro, bairro, complemento] = linha;
  return { ...sugestao(cidade, cep), logradouro, bairro, complemento };
}

async function abrir(opcoes: OpcoesCep) {
  const remoto = abrirRemoto(opcoes);
  const indice = await carregarIndice(remoto);
  const blocos = abrirBlocos(remoto, indice.cepLocal);
  const municipios = Array.from(indice.cidades, ([nome, cidade]) => ({
    chave: normalizar(nome),
    cidade,
  }));
  function encontrar({ municipio, uf }: Municipio) {
    const nome = `${municipio.trim()} · ${uf.trim().toUpperCase()}`;
    const chave = normalizar(nome);
    return indice.cidades.get(nome) ?? municipios.find((m) => m.chave === chave)?.cidade;
  }
  return { ...indice, ...blocos, municipios, encontrar };
}

/** Crie uma instância por URL e reutilize-a para compartilhar o índice e os blocos. */
export function criarClienteCep(opcoes: OpcoesCep): ClienteCep {
  const config = { url: opcoes.url.toString().trim(), fetch: opcoes.fetch };
  if (!config.url) throw new TypeError("Informe a URL do binário de CEP.");
  let pendente: ReturnType<typeof abrir> | undefined;
  function carregar() {
    pendente ??= abrir(config).catch((erro) => {
      pendente = undefined;
      throw erro;
    });
    return pendente;
  }
  return {
    async buscarCep(cep) {
      if (typeof cep !== "string" || !/^\d{5}-?\d{3}$/.test(cep))
        throw new TypeError("Informe o CEP com oito dígitos, com ou sem hífen.");
      const numero = Number(cep.replace("-", ""));
      const api = await carregar();
      const i = api.inicio(numero);
      if (api.ceps[i] !== numero) return null;
      const { cidade, local } = api.localizar(i);
      const bloco = Math.floor(local / porBloco);
      const linhas = await api.faixa(cidade, bloco, bloco);
      return endereco(cidade, linhas[local % porBloco]);
    },
    async sugerirCeps(prefixo, limite = 8) {
      validarLimite(limite);
      if (typeof prefixo !== "string" || !/^(?:\d{1,5}|\d{5}-?\d{0,3})$/.test(prefixo))
        throw new TypeError("Informe de um a oito dígitos.");
      const digitos = prefixo.replace("-", "");
      const escala = 10 ** (8 - digitos.length),
        a = Number(digitos) * escala;
      const api = await carregar();
      const lista: SugestaoCep[] = [];
      for (
        let i = api.inicio(a);
        i < api.ceps.length && api.ceps[i] < a + escala && lista.length < limite;
        i++
      )
        lista.push(sugestao(api.localizar(i).cidade, api.ceps[i]));
      return lista;
    },
    async buscarMunicipios(prefixo, limite = 8) {
      validarLimite(limite);
      const q = normalizar(prefixo);
      if (!q) return [];
      const api = await carregar();
      return api.municipios
        .filter((m) => m.chave.startsWith(q))
        .sort((a, b) => a.chave.length - b.chave.length)
        .slice(0, limite)
        .map(({ cidade: { municipio, uf } }) => ({ municipio, uf }));
    },
    async listarBairros(local) {
      const api = await carregar();
      const cidade = api.encontrar(local);
      if (!cidade) return [];
      return (await api.rotas(cidade)).map(([nome]) => nome);
    },
    async buscarEndereco({ municipio, uf, bairro, logradouro, limite = 8 }) {
      validarLimite(limite);
      const q = normalizar(logradouro);
      if (!q) return [];
      const api = await carregar();
      const cidade = api.encontrar({ municipio, uf });
      if (!cidade) return [];
      let nome: string | undefined;
      if (bairro !== undefined) {
        const rotas = await api.rotas(cidade);
        const chave = normalizar(bairro);
        nome =
          rotas.find(([b]) => b === bairro)?.[0] ??
          rotas.find(([b]) => normalizar(b) === chave)?.[0];
        if (nome === undefined) return [];
      }
      const termos = q.split(" ");
      const exatos: Endereco[] = [],
        outros: Endereco[] = [];
      for (const r of await api.enderecos(cidade, nome)) {
        const [rua, distrito, complemento] = r.linha;
        if (!rua?.trim()) continue;
        if (normalizar(rua) === q) {
          exatos.push(endereco(cidade, r));
          if (exatos.length === limite) break;
        } else if (!exatos.length && outros.length < limite) {
          const chave = normalizar(
            [rua, distrito, complemento, String(r.cep).padStart(8, "0")].join(" "),
          );
          if (termos.every((t) => chave.includes(t))) outros.push(endereco(cidade, r));
        }
      }
      return exatos.length ? exatos : outros;
    },
  };
}

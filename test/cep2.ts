import { abrirEnderecos, pesquisar, inteiro, textoValido, validar } from "../src/enderecos.js";
import { cache, normalizar, primeiro, validarLimite } from "../src/comum.js";
import { type Indice, porBloco } from "../src/formato.js";
import type { ClienteCep, Endereco, Municipio, OpcoesCep, SugestaoCep } from "../src/index.js";
import { abrirRemoto, descompactar } from "../src/remoto.js";

export type {
  ClienteCep,
  Endereco,
  FiltroEndereco,
  Municipio,
  OpcoesCep,
  SugestaoCep,
} from "../src/index.js";

export function criarClienteCep({ url, fetch }: OpcoesCep): ClienteCep {
  url = String(url).trim();
  if (!url) throw new TypeError("URL inválida");
  const indice = cache<Awaited<ReturnType<typeof abrir>>>(1);
  const carregar = () => indice("", abrir);

  async function abrir() {
    const remoto = abrirRemoto({ url, fetch });
    const dados = await remoto.ler(0, 12);
    const view = new DataView(dados.buffer, dados.byteOffset);
    const inicio = view.getUint32(8, true);
    validar(
      view.getUint32(0) === 0x43455032 &&
        view.getUint32(4, true) === remoto.tamanho &&
        inicio > 12 &&
        inicio < remoto.tamanho!,
    );
    const [tamanhos, cidades, faixas]: Indice = await descompactar(
      await remoto.ler(12, inicio),
    ).json();
    const pos = [inicio];
    for (const n of tamanhos) {
      validar(inteiro(n));
      pos.push(pos.at(-1)! + n);
    }
    validar(pos.at(-1) === remoto.tamanho && faixas.length > 0);
    validar(cidades[0][2] === 0);
    const municipios = cidades.map(([municipio, uf, a, b], i) => {
      const fim = cidades[i + 1]?.[2] ?? tamanhos.length;
      validar(
        textoValido(municipio) &&
          textoValido(uf) &&
          inteiro(a, 0) &&
          inteiro(b) &&
          a < b &&
          b < fim,
      );
      const nome = municipio + " · " + uf;
      return {
        dados: { municipio, uf },
        a,
        b,
        fim,
        nome,
        chave: normalizar(nome),
        ceps: [] as number[],
      };
    });
    // Cada faixa está em ordem nacional. Os blocos de uma cidade usam a ordem local.
    let cep = 0;
    const intervalos = faixas.map(([id, deltas]) => {
      validar(inteiro(id, 0) && id < municipios.length && textoValido(deltas));
      const cidade = municipios[id],
        inicio = cidade.ceps.length;
      // Dígitos hexadecimais em ASCII. O bit 4 sinaliza continuação.
      let salto = 0;
      for (const c of deltas) {
        const d = c.charCodeAt(0) - 35;
        validar(d >= 0 && d < 32 && (salto > 0 || d !== 16));
        salto = salto * 16 + (d & 15);
        if (d < 16) {
          cep += salto;
          validar(salto > 0 && cep < 1e8);
          cidade.ceps.push(cep);
          salto = 0;
        }
      }
      validar(!salto && cidade.ceps.length > inicio);
      return [cidade, inicio, cep] as const;
    });
    for (const m of municipios) validar(Math.ceil(m.ceps.length / porBloco) === m.b - m.a);

    const { rotas, ler } = abrirEnderecos(remoto, pos, validar);
    function cidade({ municipio, uf }: Municipio) {
      const nome = municipio.trim() + " · " + uf.trim().toUpperCase(),
        chave = normalizar(nome);
      return municipios.find((m) => m.nome === nome) ?? municipios.find((m) => m.chave === chave);
    }
    return { municipios, intervalos, rotas, ler, cidade };
  }

  // Sem limite, a consulta exata carrega um bloco. Com limite, só consulta o índice.
  function consultar(texto: string): Promise<Endereco[]>;
  function consultar(texto: string, limite: number): Promise<SugestaoCep[]>;
  async function consultar(texto: string, limite?: number) {
    if (
      !textoValido(texto) ||
      !(limite ? /^(?:\d{1,5}|\d{5}-?\d{0,3})$/ : /^\d{5}-?\d{3}$/).test(texto)
    )
      throw new TypeError("CEP inválido");
    const q = texto.replace("-", ""),
      a = +q.padEnd(8, "0"),
      b = +q.padEnd(8, "9");
    const { intervalos, ler } = await carregar(),
      lista: SugestaoCep[] = [];
    for (
      let i = primeiro(intervalos.length, (j) => intervalos[j][2] >= a);
      i < intervalos.length;
      i++
    ) {
      const [m, inicio, fim] = intervalos[i];
      const { ceps } = m;
      for (
        let k = Math.max(
          inicio,
          primeiro(ceps.length, (j) => ceps[j] >= a),
        );
        ceps[k] <= fim;
        k++
      ) {
        if (ceps[k] > b) return lista;
        if (!limite) {
          const bloco = m.a + Math.floor(k / porBloco);
          return [{ ...(await ler(m, bloco, bloco + 1))[k % porBloco] }];
        }
        lista.push({ ...m.dados, cep: String(ceps[k]).padStart(8, "0") });
        if (lista.length === limite) return lista;
      }
    }
    return lista;
  }

  return {
    async buscarCep(cep) {
      return (await consultar(cep))[0] ?? null;
    },
    async sugerirCeps(prefixo, limite = 8) {
      validarLimite(limite);
      return consultar(prefixo, limite);
    },
    async buscarMunicipios(prefixo, limite = 8) {
      validarLimite(limite);
      const q = normalizar(prefixo);
      if (!q) return [];
      return (await carregar()).municipios
        .filter((m) => m.chave.startsWith(q))
        .slice(0, limite)
        .map((m) => ({ ...m.dados }));
    },
    async listarBairros(local) {
      const { cidade, rotas } = await carregar(),
        m = cidade(local);
      return m ? (await rotas(m)).map(([nome]) => nome) : [];
    },
    async buscarEndereco(filtro) {
      const { logradouro, bairro, limite = 8 } = filtro;
      validarLimite(limite);
      const q = normalizar(logradouro);
      if (!q) return [];
      const { ler, rotas, cidade } = await carregar(),
        m = cidade(filtro);
      if (!m) return [];

      return pesquisar({ ler, rotas }, m, q, bairro, limite);
    },
  };
}

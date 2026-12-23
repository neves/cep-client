import { type Cidade, type Intervalo, porBloco } from "./indice.js";
import { type abrirRemoto, type Bytes, descompactar } from "./remoto.js";

type Campo = string | null;
type Linha = [logradouro: Campo, bairro: Campo, complemento: Campo];
type Bloco =
  | [0, Linha[]]
  | [1, string[], [number | null, Campo, Campo][]]
  | [2, [Campo[], Campo[], Campo[]]];
type Rota = [bairro: string, pares: number[]];
type Extra = [delta: number, logradouro: string, complemento?: string];

export interface Registro {
  cep: number;
  linha: Linha;
}

async function abrirBloco(bytes: Bytes, tamanho: number) {
  const bloco: Bloco = await descompactar(bytes).json();
  let linhas: Linha[];
  switch (bloco[0]) {
    case 0:
      linhas = bloco[1];
      break;
    case 1: {
      const nomes = bloco[1];
      linhas = bloco[2].map(([id, b, c]) => [id === null ? null : nomes[id], b, c]);
      break;
    }
    case 2: {
      const [ruas, bairros, trechos] = bloco[1];
      linhas = ruas.map((rua, i) => [rua, bairros[i], trechos[i]]);
      break;
    }
    default:
      throw new Error("Formato de bloco desconhecido.");
  }
  if (
    linhas.length !== tamanho ||
    !linhas.every(
      (linha) =>
        Array.isArray(linha) &&
        linha.length === 3 &&
        linha.every((campo) => campo === null || typeof campo === "string"),
    )
  )
    throw new Error("Bloco de endereços inválido.");
  return linhas;
}

// A promessa compartilha o download entre consultas simultâneas.
// Uma falha não deve impedir uma nova tentativa.
function cache<T>(limite: number) {
  const itens = new Map<string, Promise<T>>();
  return (chave: string, carregar: () => Promise<T>) => {
    const encontrado = itens.get(chave);
    if (encontrado) return encontrado;
    const pedido = carregar().catch((erro) => {
      if (itens.get(chave) === pedido) itens.delete(chave);
      throw erro;
    });
    itens.set(chave, pedido);
    if (itens.size > limite) {
      const maisAntigo = itens.keys().next();
      if (!maisAntigo.done) itens.delete(maisAntigo.value);
    }
    return pedido;
  };
}

export function abrirBlocos(
  remoto: ReturnType<typeof abrirRemoto>,
  cepLocal: (cidade: Cidade, local: number) => number,
) {
  const pequenos = cache<Registro[]>(128);
  const grandes = cache<Registro[]>(2);
  const catalogos = cache<Rota[]>(16);

  function rotas(cidade: Cidade) {
    return catalogos(cidade.bairros.join(), async () => {
      const lista: Rota[] = await descompactar(await remoto.ler(...cidade.bairros)).json();
      if (
        !Array.isArray(lista) ||
        !lista.every(
          ([nome, pares]) =>
            typeof nome === "string" &&
            Array.isArray(pares) &&
            pares.length % 2 === 0 &&
            pares.every((i) => Number.isInteger(i) && i >= 0 && i < cidade.blocos.length - 1),
        )
      )
        throw new Error("Catálogo de bairros inválido.");
      return lista;
    });
  }

  function faixa(cidade: Cidade, a: number, b: number) {
    const offsets = cidade.blocos;
    const inicio = offsets[a],
      fim = offsets[b + 1];
    const lembrar = a === b ? pequenos : grandes;
    return lembrar(`${inicio},${fim}`, async () => {
      const bytes = await remoto.ler(inicio, fim);
      const registros: Registro[] = [];
      for (let i = a; i <= b; i++) {
        const base = i * porBloco;
        const bloco = bytes.subarray(offsets[i] - inicio, offsets[i + 1] - inicio);
        const linhas = await abrirBloco(bloco, Math.min(porBloco, cidade.total - base));
        for (const [j, linha] of linhas.entries())
          registros.push({ cep: cepLocal(cidade, base + j), linha });
      }
      return registros;
    });
  }

  function extra(intervalo: Intervalo, bairro: string) {
    return pequenos(intervalo.join(), async () => {
      const dados: Extra[] = await descompactar(await remoto.ler(...intervalo)).json();
      let cep = 0;
      return dados.map(([salto, rua, trecho]) => {
        cep += salto;
        if (
          !Number.isInteger(salto) ||
          salto <= 0 ||
          cep >= 1e8 ||
          typeof rua !== "string" ||
          (trecho !== undefined && typeof trecho !== "string")
        )
          throw new Error("Anexo de bairro inválido.");
        return { cep, linha: [rua, bairro, trecho ?? null] as Linha };
      });
    });
  }

  async function enderecos(cidade: Cidade, bairro?: string) {
    if (bairro === undefined) return faixa(cidade, 0, cidade.blocos.length - 2);
    const lista = await rotas(cidade);
    const i = lista.findIndex(([nome]) => nome === bairro);
    if (i < 0) return [];
    const [, pares] = lista[i];
    if (!pares.length) {
      const intervalo = cidade.extras.get(i);
      if (!intervalo) throw new Error("Anexo de bairro ausente.");
      return extra(intervalo, bairro);
    }
    const resultado: Registro[] = [];
    for (let j = 0; j < pares.length; j += 2) {
      if (pares[j] > pares[j + 1]) throw new Error("Faixa de bairro inválida.");
      for (const r of await faixa(cidade, pares[j], pares[j + 1])) {
        if (r.linha[1]?.trim() === bairro) resultado.push(r);
      }
    }
    return resultado;
  }
  return { faixa, rotas, enderecos };
}

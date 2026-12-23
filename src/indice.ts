import { type abrirRemoto, type Bytes, descompactar } from "./remoto.js";

export const porBloco = 128;
const cabecalho = 24;

export interface Municipio {
  municipio: string;
  uf: string;
}

export interface Cidade extends Municipio {
  total: number;
  faixas: Faixa[];
  blocos: number[];
  bairros: Intervalo;
  extras: Map<number, Intervalo>;
}

export type Intervalo = [inicio: number, fim: number];

// Um município pode reaparecer depois de CEPs de outras cidades.
// Mantemos uma única lista de CEPs e dois índices sobre suas faixas.
interface Faixa {
  nacional: number;
  local: number;
  cidade: Cidade;
}

function primeiro(tamanho: number, atende: (i: number) => boolean) {
  let a = 0,
    b = tamanho;
  while (a < b) {
    const meio = (a + b) >>> 1;
    if (atende(meio)) b = meio;
    else a = meio + 1;
  }
  return a;
}

function decodificar(delta: Bytes, total: number) {
  const ceps = new Uint32Array(total);
  let i = 0,
    cep = 0,
    salto = 0,
    fator = 1;
  for (const byte of delta) {
    salto += (byte & 127) * fator;
    if (byte & 128) {
      fator *= 128;
      if (fator > 128 ** 3) throw new Error("Delta de CEP inválido.");
      continue;
    }
    cep += salto;
    if (!salto || cep >= 1e8) throw new Error("Ordem de CEPs inválida.");
    ceps[i++] = cep;
    salto = 0;
    fator = 1;
  }
  if (fator !== 1 || i !== total) throw new Error("Índice de CEPs incompleto.");
  return ceps;
}

function lerCidades(texto: string, ceps: Uint32Array) {
  const cidades = new Map<string, Cidade>();
  const faixas: Faixa[] = [];
  let cep = 0;
  for (const linha of texto.split("\n")) {
    const sep = linha.indexOf(" ");
    cep += Number(linha.slice(0, sep));
    const nacional = primeiro(ceps.length, (i) => ceps[i] >= cep);
    const anterior = faixas.at(-1);
    if (ceps[nacional] !== cep || (anterior ? nacional <= anterior.nacional : nacional !== 0))
      throw new Error("Faixa municipal inválida.");
    if (anterior) anterior.cidade.total += nacional - anterior.nacional;
    const nome: string = JSON.parse(linha.slice(sep + 1));
    let cidade = cidades.get(nome);
    if (!cidade) {
      const [municipio, uf] = nome.split(" · ");
      if (!municipio || !uf) throw new Error("Município inválido.");
      cidade = {
        municipio,
        uf,
        total: 0,
        faixas: [],
        blocos: [],
        bairros: [0, 0],
        extras: new Map(),
      };
      cidades.set(nome, cidade);
    }
    const faixa = { cidade, nacional, local: cidade.total };
    cidade.faixas.push(faixa);
    faixas.push(faixa);
  }
  const ultima = faixas[faixas.length - 1];
  ultima.cidade.total += ceps.length - ultima.nacional;
  return { cidades, faixas };
}

function lerPosicoes(tabela: DataView, cidades: Iterable<Cidade>, inicio: number, bytes: number) {
  let pos = 0,
    cursor = inicio;
  function numero() {
    const n = tabela.getUint16(pos, true);
    pos += 2;
    return n;
  }
  function proximo(): Intervalo {
    const a = cursor;
    cursor += numero();
    if (cursor <= a || cursor > bytes) throw new Error("Posição de bloco inválida.");
    return [a, cursor];
  }
  for (const cidade of cidades) {
    cidade.blocos.push(cursor);
    for (let i = 0; i < cidade.total; i += porBloco) cidade.blocos.push(proximo()[1]);
    cidade.bairros = proximo();
    for (let n = numero(); n > 0; n--) cidade.extras.set(numero(), proximo());
  }
  if (cursor !== bytes || pos !== tabela.byteLength)
    throw new Error("Tabela de posições incompatível.");
}

export async function carregarIndice(remoto: ReturnType<typeof abrirRemoto>) {
  const dados = await remoto.ler(0, cabecalho);
  if (new TextDecoder().decode(dados.subarray(0, 4)) !== "CEP1")
    throw new Error("Formato incompatível. Esperado um binário CEP1.");
  const view = new DataView(dados.buffer, dados.byteOffset, dados.byteLength);
  const bytes = view.getUint32(4, true),
    total = view.getUint32(8, true);
  const delta = view.getUint32(12, true);
  const municipios = delta + view.getUint32(16, true);
  const inicio = cabecalho + municipios + view.getUint32(20, true);
  if (bytes !== remoto.tamanho || inicio >= bytes || !total || total >= 1e8)
    throw new Error("Cabeçalho CEP1 inválido.");

  const indice = await remoto.ler(cabecalho, inicio);
  const saltos = await descompactar(indice.subarray(0, delta)).arrayBuffer();
  if (saltos.byteLength < total) throw new Error("Índice de CEPs truncado.");
  const ceps = decodificar(new Uint8Array(saltos), total);
  const nomes = await descompactar(indice.subarray(delta, municipios)).text();
  const { cidades, faixas } = lerCidades(nomes, ceps);
  const posicoes = await descompactar(indice.subarray(municipios)).arrayBuffer();
  lerPosicoes(new DataView(posicoes), cidades.values(), inicio, bytes);

  function localizar(i: number) {
    const faixa = faixas[primeiro(faixas.length, (j) => faixas[j].nacional > i) - 1];
    return { cidade: faixa.cidade, local: faixa.local + i - faixa.nacional };
  }
  function cepLocal(cidade: Cidade, local: number) {
    const lista = cidade.faixas;
    const faixa = lista[primeiro(lista.length, (j) => lista[j].local > local) - 1];
    return ceps[faixa.nacional + local - faixa.local];
  }
  return {
    cidades,
    ceps,
    localizar,
    cepLocal,
    inicio: (cep: number) => primeiro(ceps.length, (i) => ceps[i] >= cep),
  };
}

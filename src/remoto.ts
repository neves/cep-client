export interface OpcoesCep {
  /** URL do arquivo CEP1. Também aceita caminhos relativos à página. */
  url: string | URL;
  /** Permite personalizar o transporte HTTP. */
  fetch?: (url: string, init: RequestInit) => Promise<Response>;
}

export type Bytes = Uint8Array<ArrayBuffer>;

export function abrirRemoto(opcoes: OpcoesCep) {
  const url = String(opcoes.url);
  const obter = opcoes.fetch ?? globalThis.fetch.bind(globalThis);
  let completo: Bytes | undefined;
  let tamanho: number | undefined;

  // O limite final é exclusivo internamente e inclusivo no protocolo HTTP.
  async function ler(inicio: number, fim: number): Promise<Bytes> {
    if (completo) return completo.subarray(inicio, fim);
    const faixa = `${inicio}-${fim - 1}`;
    const resposta = await obter(url, { headers: { Range: `bytes=${faixa}` } });
    if (resposta.status === 200) {
      const dados = new Uint8Array(await resposta.arrayBuffer());
      if (dados.length < fim || (tamanho !== undefined && dados.length !== tamanho))
        throw new Error("Tamanho incorreto do binário de CEP.");
      tamanho = dados.length;
      completo = dados;
      return dados.subarray(inicio, fim);
    }
    if (resposta.status !== 206)
      throw new Error(`Falha ao baixar o binário de CEP (HTTP ${resposta.status}).`);

    const intervalo = resposta.headers.get("Content-Range");
    const total = Number(intervalo?.split("/")[1]);
    if (
      !Number.isSafeInteger(total) ||
      total < fim ||
      intervalo !== `bytes ${faixa}/${total}` ||
      (tamanho !== undefined && tamanho !== total)
    )
      throw new Error("Content-Range inválido ou inacessível. Verifique o CORS da CDN.");
    const dados = new Uint8Array(await resposta.arrayBuffer());
    if (dados.length !== fim - inicio) throw new Error("Intervalo de CEP incompleto.");
    tamanho = total;
    return dados;
  }
  return {
    ler,
    get tamanho() {
      return tamanho;
    },
  };
}

export function descompactar(dados: Bytes) {
  const fluxo = new Blob([dados]).stream().pipeThrough(new DecompressionStream("gzip"));
  return new Response(fluxo);
}

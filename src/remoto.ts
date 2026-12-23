import type { OpcoesCep } from "./index.js";
export type { OpcoesCep } from "./index.js";
export type Bytes = Uint8Array<ArrayBuffer>;

async function bytes(resposta: Response) {
  return new Uint8Array(await resposta.arrayBuffer());
}

export function abrirRemoto(opcoes: OpcoesCep) {
  const url = String(opcoes.url);
  const obter = opcoes.fetch ?? fetch;
  let completo: Bytes | undefined;
  let tamanho: number | undefined;

  // O limite final é exclusivo internamente e inclusivo no protocolo HTTP.
  async function ler(inicio: number, fim: number): Promise<Bytes> {
    if (completo) return completo.subarray(inicio, fim);
    const faixa = `${inicio}-${fim - 1}`;
    const headers: Record<string, string> = { Range: `bytes=${faixa}` };
    // No Bun, peça os bytes originais. O navegador controla Accept-Encoding.
    if ("Bun" in globalThis) headers["Accept-Encoding"] = "identity";
    const resposta = await obter(url, { headers });
    const { status } = resposta;
    if (status !== 200 && status !== 206) throw new Error(`HTTP ${status}`);
    if (status === 200) {
      const dados = await bytes(resposta);
      if (dados.length < fim || (tamanho && dados.length !== tamanho))
        throw new Error("Tamanho incorreto.");
      tamanho = dados.length;
      completo = dados;
      return dados.subarray(inicio, fim);
    }

    const intervalo = resposta.headers.get("Content-Range");
    const total = Number(intervalo?.split("/")[1]);
    if (
      !Number.isSafeInteger(total) ||
      total < fim ||
      intervalo !== `bytes ${faixa}/${total}` ||
      (tamanho && tamanho !== total)
    )
      throw new Error("Content-Range inválido (CORS?).");
    const dados = await bytes(resposta);
    if (dados.length !== fim - inicio) throw new Error("Intervalo incompleto.");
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

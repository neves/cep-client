import { assinaturaExists } from "./deltas.js";
import type { OpcoesCep } from "./index.js";

export function criarClienteExists({ url, fetch: obter = fetch }: OpcoesCep) {
  const caminho = String(url).trim();
  if (!caminho) throw TypeError();
  const indices: Record<string, ReturnType<typeof carregar>> = Object.create(null);
  async function carregar(url: string) {
    const resposta = await obter(url, {});
    if (resposta.status !== 200) throw Error("HTTP " + resposta.status);
    const dados = await resposta.arrayBuffer();
    const view = new DataView(dados);
    const bytes = new Uint8Array(dados);
    const total = view.getUint32(4, true);
    function validar(ok: boolean) {
      if (!ok) throw Error();
    }
    validar(view.getUint32(0) === assinaturaExists && total <= bytes.length - 8);
    const blocos = (total + 63) >>> 6;
    const ceps = new Uint32Array(blocos),
      pos = ceps.slice();
    // O cursor só é usado em trechos síncronos. Cada consulta o reposiciona.
    let p = 8;
    function delta() {
      let n = 0,
        shift = 0,
        b;
      do {
        b = bytes[p++];
        n |= (b & 127) << shift;
        shift += 7;
      } while (b >= 128 && shift < 28);
      validar(b < 128 && n > 0);
      return n;
    }
    let cep = 0;
    for (let i = 0; i < total; i++) {
      cep += delta();
      // Primeiro CEP do bloco e posição do delta seguinte.
      if (!(i & 63)) {
        ceps[i >> 6] = cep;
        pos[i >> 6] = p;
      }
    }
    validar(p === bytes.length && cep < 1e8);
    return (n: number) => {
      let a = 0,
        b = blocos;
      while (a + 1 < b) {
        const m = (a + b) >>> 1;
        if (ceps[m] <= n) a = m;
        else b = m;
      }
      p = pos[a];
      let x = ceps[a];
      for (let i = 1; x < n && i < 64 && p < bytes.length; i++) x += delta();
      return x === n;
    };
  }
  return {
    async exists(cep: string): Promise<boolean> {
      if (typeof cep !== "string" || !/^\d{5}-?\d{3}$/.test(cep)) throw TypeError();
      const key = caminho.replace("{prefix}", cep.slice(0, 2));
      const indice = (indices[key] ??= carregar(key).catch((erro) => {
        delete indices[key];
        throw erro;
      }));
      return (await indice)(+cep.replace("-", ""));
    },
  };
}

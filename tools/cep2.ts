import { normalizar } from "../src/comum.js";
import { abrirBlocos } from "../src/blocos.js";
import { type Indice, type Rota, porBloco } from "../src/formato.js";
import { carregarIndice, porBloco as tamanhoCEP1 } from "../src/indice.js";
import type { Bytes } from "../src/remoto.js";

function compactar(dados: unknown) {
  return Bun.gzipSync(new TextEncoder().encode(JSON.stringify(dados)), { level: 9 }).slice();
}

export async function converter(dados: Bytes) {
  const remoto = {
    tamanho: dados.length,
    ler: async (a: number, b: number) => dados.subarray(a, b),
  };
  const indice = await carregarIndice(remoto);
  const blocos = abrirBlocos(remoto, indice.cepLocal);
  const partes: Bytes[] = [];
  const cidades: Indice[1] = [],
    ordem: [number, number][] = [];
  const grupo = porBloco / tamanhoCEP1;
  // A busca de município prefere o menor nome normalizado. Empates seguem
  // a ordem original dos CEPs. A tabela de faixas preserva a ordem nacional.
  const nomes = Array.from(indice.cidades, ([nome, cidade]) => ({
    cidade,
    tamanho: normalizar(nome).length,
  }));
  nomes.sort((a, b) => a.tamanho - b.tamanho);
  for (const { cidade } of nomes) {
    const { municipio, uf } = cidade;
    for (const f of cidade.faixas) ordem.push([f.nacional, cidades.length]);
    const inicio = partes.length;
    const total = cidade.blocos.length - 1;
    for (let i = 0; i < total; i += grupo) {
      const linhas = await blocos.faixa(cidade, i, Math.min(i + grupo, total) - 1);
      partes.push(compactar(linhas.map(({ linha }) => [linha[0], linha[1]])));
    }
    const catalogo = partes.length;
    cidades.push([municipio, uf, inicio, catalogo]);
    const rotas: Rota[] = [],
      anexos: Bytes[] = [];
    for (const [nome, pares] of await blocos.rotas(cidade)) {
      const referencias: Rota[1] = [];
      if (!pares.length) {
        const id = catalogo + 1 + anexos.length;
        const linhas = await blocos.enderecos(cidade, nome);
        let anterior = 0;
        anexos.push(
          compactar(
            linhas.map(({ cep, linha }) => {
              const salto = cep - anterior;
              anterior = cep;
              return [linha[0], linha[1], salto];
            }),
          ),
        );
        referencias.push([id, id + 1]);
      }
      // Reunir faixas que se tocam após juntar blocos do CEP1.
      for (let j = 0; j < pares.length; j += 2) {
        const a = inicio + Math.floor(pares[j] / grupo),
          b = inicio + Math.floor(pares[j + 1] / grupo) + 1;
        const ultima = referencias.at(-1);
        if (ultima && a <= ultima[1]) ultima[1] = Math.max(ultima[1], b);
        else referencias.push([a, b]);
      }
      rotas.push([nome, referencias]);
    }
    partes.push(compactar(rotas), ...anexos);
  }
  ordem.sort((a, b) => a[0] - b[0]);
  const { ceps } = indice;
  const faixas: Indice[2] = ordem.map(([n, id], i) => {
    const fim = ordem[i + 1]?.[0] ?? ceps.length;
    let deltas = "";
    for (let j = n; j < fim; j++) {
      let d = ceps[j] - (ceps[j - 1] ?? 0);
      // 35..50 para o último dígito, 51..66 para os anteriores, sem escapes JSON.
      let texto = String.fromCharCode(35 + (d & 15));
      while ((d >>>= 4) > 0) texto = String.fromCharCode(51 + (d & 15)) + texto;
      deltas += texto;
    }
    return [id, deltas];
  });
  const tamanhos = partes.map((b) => b.length);
  const tabela = compactar([tamanhos, cidades, faixas] satisfies Indice);
  const cabecalho = new DataView(new ArrayBuffer(12));
  cabecalho.setUint32(0, 0x43455032);
  cabecalho.setUint32(4, 12 + tabela.length + tamanhos.reduce((a, b) => a + b), true);
  cabecalho.setUint32(8, 12 + tabela.length, true);
  return new Blob([cabecalho, tabela, ...partes]).bytes();
}

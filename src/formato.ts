// As posições e os intervalos de blocos usam fim exclusivo.
export const porBloco = 256;
type Cidade = [municipio: string, uf: string, inicio: number, catalogo: number];
type Faixa = [cidade: number, deltas: string];
export type Indice = [tamanhos: number[], cidades: Cidade[], faixas: Faixa[]];
export type Rota = [bairro: string, blocos: [number, number][]];
type Campo = string | null;
// Bases anteriores incluem um campo extra antes do salto dos anexos.
export type Linha = [logradouro: Campo, bairro: Campo, legado?: Campo];
export type LinhaAnexo = [Campo, Campo, number] | [Campo, Campo, Campo, number];

export function linhaValida(linha: unknown, anexo = false) {
  if (!Array.isArray(linha)) return false;
  const campos = linha.length - Number(anexo);
  return (
    (campos === 2 || campos === 3) &&
    linha.every((valor, i) => i === campos || valor === null || typeof valor === "string")
  );
}

// As posições e os intervalos de blocos usam fim exclusivo.
export const porBloco = 256;
type Cidade = [municipio: string, uf: string, inicio: number, catalogo: number];
type Faixa = [cidade: number, deltas: string];
export type Indice = [tamanhos: number[], cidades: Cidade[], faixas: Faixa[]];
export type Rota = [bairro: string, blocos: [number, number][]];
type Campo = string | null;
export type Linha = [logradouro: Campo, bairro: Campo, complemento: Campo, salto?: number];

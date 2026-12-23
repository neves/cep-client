export const assinatura = 0x43455033;
export const nacional = 10000;
export const cabecalho = (nacional + 2) * 8;
export type Grupo = [
  municipio: string,
  uf: string,
  offset: number,
  bytes: number,
  linha: number,
  deltas: string,
  codigoIbge?: number,
  ddd?: number,
];
export type Local = [
  municipio: string,
  uf: string,
  offset: number,
  primeiro: number,
  catalogo: number,
  meta: number,
  fim: number,
  codigoIbge?: number,
  ddd?: number,
];
export function verificar(ok: boolean) {
  if (!ok) throw new Error("CEP3 inválido.");
}
export function* numeros(deltas: string, base: number) {
  let salto = 0;
  for (const c of deltas) {
    const d = c.charCodeAt(0) - 35;
    verificar(d >= 0 && d < 32 && (salto > 0 || d !== 16));
    salto = salto * 16 + (d & 15);
    if (d < 16) {
      base += salto;
      verificar(salto > 0 && base < 1e8);
      yield base;
      salto = 0;
    }
  }
  verificar(!salto);
}

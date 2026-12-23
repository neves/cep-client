export const assinaturaExists = 0x43455831; // CEX1
export function lerDeltas(
  delta: Uint8Array,
  total: number,
  receber: (cep: number, i: number) => void,
) {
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
    receber(cep, i++);
    salto = 0;
    fator = 1;
  }
  if (fator !== 1 || i !== total) throw new Error("Índice de CEPs incompleto.");
}

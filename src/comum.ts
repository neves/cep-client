export function normalizar(texto: string) {
  return texto
    .normalize("NFD")
    .replace(/\p{M}/gu, "")
    .toLowerCase()
    .replace(/[^a-z0-9]+/g, " ")
    .trim();
}

export function validarLimite(limite: number) {
  if (!Number.isSafeInteger(limite) || limite < 1) throw new RangeError("Limite inválido.");
}

export function primeiro(tamanho: number, atende: (i: number) => boolean) {
  let a = 0,
    b = tamanho;
  while (a < b) {
    const meio = (a + b) >>> 1;
    if (atende(meio)) b = meio;
    else a = meio + 1;
  }
  return a;
}

// A promessa compartilha o download entre consultas simultâneas.
// Uma falha não deve impedir uma nova tentativa.
export function cache<T>(limite: number) {
  const itens = new Map<string, Promise<T>>();
  return (chave: string, carregar: () => Promise<T>) => {
    const encontrado = itens.get(chave);
    if (encontrado) return encontrado;
    const pedido = carregar().catch((erro) => {
      if (itens.get(chave) === pedido) itens.delete(chave);
      throw erro;
    });
    itens.set(chave, pedido);
    if (itens.size > limite) itens.delete(itens.keys().next().value!);
    return pedido;
  };
}

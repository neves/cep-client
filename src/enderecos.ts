import { cache, normalizar } from "./comum.js";
import { type Rota, type Linha, porBloco } from "./formato.js";
import type { Municipio, Endereco } from "./index.js";
import { type abrirRemoto, descompactar } from "./remoto.js";
type Local = { dados: Municipio; a: number; b: number; fim: number; ceps: number[] };
const array = Array.isArray;

export function validar(ok: boolean) {
  if (!ok) throw new Error("CEP2 inválido.");
}

export function textoValido(s: string) {
  return typeof s === "string" && s.length > 0;
}

export function inteiro(n: number, minimo = 1) {
  return Number.isInteger(n) && n >= minimo;
}

export function abrirEnderecos(
  remoto: ReturnType<typeof abrirRemoto>,
  pos: number[],
  validar: (ok: boolean) => void,
) {
  const catalogos = cache<Rota[]>(16),
    pequenos = cache<Endereco[]>(128),
    grandes = cache<Endereco[]>(2);

  // Para cada cidade, [a,b) contém os endereços, b é o catálogo e (b,fim) os anexos.
  function rotas({ a, b, fim }: Local) {
    return catalogos(String(b), async () => {
      const lista: Rota[] = await descompactar(await remoto.ler(pos[b], pos[b + 1])).json();
      validar(
        array(lista) &&
          lista.every(
            ([nome, pares]) =>
              textoValido(nome) &&
              array(pares) &&
              pares.length > 0 &&
              pares.every(
                ([i, j]) =>
                  inteiro(i, 0) &&
                  inteiro(j) &&
                  i < j &&
                  i >= a &&
                  (j <= b || (i > b && j === i + 1 && j <= fim)),
              ),
          ),
      );
      return lista;
    });
  }

  function ler({ dados, ceps, a, b }: Local, de: number, ate: number) {
    return (ate === de + 1 ? pequenos : grandes)(de + "," + ate, async () => {
      const bytes = await remoto.ler(pos[de], pos[ate]);
      const registros: Endereco[] = [];
      for (let i = de; i < ate; i++) {
        const linhas: Linha[] = await descompactar(
          bytes.subarray(pos[i] - pos[de], pos[i + 1] - pos[de]),
        ).json();
        let local = (i - a) * porBloco,
          numero = 0;
        const anexo = i > b;
        validar(
          array(linhas) && (anexo || linhas.length === Math.min(porBloco, ceps.length - local)),
        );
        for (const linha of linhas) {
          const [logradouro, bairro, complemento, salto = 0] = linha;
          validar(
            array(linha) &&
              linha.length === (anexo ? 4 : 3) &&
              [logradouro, bairro, complemento].every((x) => x === null || typeof x === "string"),
          );
          if (anexo) {
            numero += salto;
            validar(inteiro(salto) && numero < 1e8);
          } else numero = ceps[local++];
          registros.push({
            ...dados,
            cep: String(numero).padStart(8, "0"),
            logradouro,
            bairro,
            complemento,
          });
        }
      }
      return registros;
    });
  }

  return { rotas, ler };
}
export async function pesquisar(
  { ler, rotas }: ReturnType<typeof abrirEnderecos>,
  m: Local,
  q: string,
  bairro: string | undefined,
  limite: number,
) {
  let rota: Rota = ["", [[m.a, m.b]]];
  if (bairro !== undefined) {
    const lista = await rotas(m),
      chave = normalizar(bairro);
    const r = lista.find(([n]) => n === bairro) ?? lista.find(([n]) => normalizar(n) === chave);
    if (!r) return [];
    rota = r;
  }
  const exatos: Endereco[] = [],
    outros: Endereco[] = [],
    termos = q.split(" ");
  for (const [a, b] of rota[1])
    for (const r of await ler(m, a, b)) {
      const { logradouro: rua, bairro: distrito, complemento, cep } = r;
      if (!rua?.trim() || (bairro !== undefined && distrito?.trim() !== rota[0])) continue;
      if (normalizar(rua) === q) {
        exatos.push({ ...r });
        if (exatos.length === limite) return exatos;
      } else if (!exatos.length && outros.length < limite) {
        const chave = normalizar([rua, distrito, complemento, cep].join(" "));
        if (termos.every((t) => chave.includes(t))) outros.push({ ...r });
      }
    }
  return exatos.length ? exatos : outros;
}

# cep-client

Consultas de CEP e endereço no navegador a partir de um único arquivo remoto no formato
`CEP3`. Módulo ESM em TypeScript, sem dependências de execução. Requer `fetch`,
`DecompressionStream("gzip")` e as APIs de streams do navegador.

[Experimente a demonstração](https://neves.github.io/cep-client/) · [Base de CEPs](https://github.com/neves/cep)

## Instalação

```sh
npm install cep-client
```

## Uso

Com o pacote instalado, crie uma instância e reutilize-a entre consultas. A URL abaixo
é ilustrativa. Substitua-a pela URL pública do arquivo CEP3 da sua CDN.

```ts
import { criarClienteCep } from "cep-client";

const cliente = criarClienteCep({
  url: "https://cdn.example.com/cep3-327cfde078400f0484b8.bin",
});

const endereco = await cliente.buscarCep("01001-000");
// { cep: "01001000", municipio: "São Paulo", uf: "SP",
//   logradouro: "Praça da Sé", bairro: "Sé" }

const sugestoes = await cliente.sugerirCeps("01001", 5);
const cidades = await cliente.buscarMunicipios("sao paulo");
const cidade = { municipio: "São Paulo", uf: "SP" };
const bairros = await cliente.listarBairros(cidade);
const resultados = await cliente.buscarEndereco({
  ...cidade,
  bairro: "Sé",
  logradouro: "praca da se",
  limite: 5,
});
```

- `buscarCep` aceita texto com oito dígitos e hífen opcional. Retorna `null` se o CEP
  não existir. O CEP retornado preserva os zeros iniciais. Logradouro e bairro podem ser `null`.
- `sugerirCeps` recebe um prefixo de um a oito dígitos e retorna CEP, município e UF.
- `buscarMunicipios` pesquisa pelo início do nome, opcionalmente seguido da UF.
- `listarBairros` retorna os bairros com logradouros cadastrados.
- `buscarEndereco` ignora acentos e caixa. Se houver nomes de via idênticos à busca,
  retorna essas correspondências. Caso contrário, procura os termos no endereço,
  incluindo bairro e CEP. Sem bairro, lê os blocos de todo o município.
  Para cidades grandes, selecione o bairro primeiro.

As sugestões e a busca de endereços retornam até oito resultados por padrão. As buscas
em lista retornam `[]` quando não há correspondências. Entradas de CEP inválidas,
falhas de rede e arquivos incompatíveis rejeitam a promessa. É possível repetir a
consulta após uma falha. A opção `fetch` permite fornecer um transporte personalizado.

## Entrega pela CDN

Desde a versão 0.0.2, o cliente exige uma base CEP3. Ao migrar da 0.0.1, atualize também a URL.
Baixe a base na demonstração ou converta a saída CEP1 de `bun run demanda` do
projeto [cep](https://github.com/neves/cep) neste repositório.

```sh
mkdir -p .tmp
bun run convert:cep3 .pages/cep-44615070041323adee77.bin .tmp/cep3.bin
```

Na versão 0.0.4, o campo `complemento` foi removido de `Endereco` e da busca por endereço.
O cliente ainda lê arquivos CEP3 antigos, ignorando esse campo. Os novos
arquivos omitem esse campo e exigem a atualização do cliente antes da troca de URL.
Publique o arquivo convertido em uma URL imutável e recrie o cliente ao mudar a base.

Configure a origem e a CDN para entregar os bytes originais, com `Content-Length`,
sem aplicar `Content-Encoding`. Para evitar baixar a base inteira, aceite pedidos
`Range` e responda com HTTP 206 e `Content-Range`. Para uso entre origens, permita
GET e o cabeçalho Range e exponha Content-Range. Exemplo para um arquivo público
com URL imutável e frontend em https://app.example.com

```http
Content-Type: application/octet-stream
Cache-Control: public, max-age=31536000, immutable, no-transform
Accept-Ranges: bytes
Access-Control-Allow-Origin: https://app.example.com
Access-Control-Allow-Headers: Range
Access-Control-Expose-Headers: Content-Range
```

## Organização do CEP3

Publique somente o CEP3 para esse cliente. A consulta exata lê duas entradas
contíguas do diretório (16 bytes), o índice dos quatro primeiros dígitos e o
bloco de endereços. Cada entrada contém a assinatura ASCII `CEP3` e uma posição
uint32 little-endian. As posições 0 a 9999 identificam prefixos, a 10000 indica
a tabela municipal e a 10001 indica o fim do arquivo. Os intervalos são semiabertos.
As sugestões percorrem os prefixos em ordem até atingir o limite.

As buscas por nome usam a tabela municipal e carregam sob demanda os metadados,
o catálogo e os blocos do município escolhido. Consultas em muitos municípios
podem gerar mais pedidos do que com o índice nacional do CEP1. Sem suporte a
Range, o cliente recebe e reutiliza o arquivo completo.

## Desenvolvimento

```sh
mise exec -- bun install --frozen-lockfile --network-concurrency=1
mise exec -- bun run fmt
mise exec -- bun run lint
mise exec -- bun test
mise exec -- bun run build
mise exec -- bun pm pack
```

O build gera `dist/index.js`, `dist/index.min.js` e `dist/index.d.ts`.
O pacote npm inclui somente a distribuição, o manifesto e este README.
Para testar antes da publicação, instale o arquivo gerado com
`bun add /caminho/cep-client-0.0.4.tgz` no projeto consumidor.

## Página de demonstração

O código da página fica em `site/`. Para montar a versão estática, passe um binário
pronto para o build. É possível [baixar o arquivo da demo](https://raw.githubusercontent.com/neves/cep-client/gh-pages/cep-44615070041323adee77.bin)
ou usar a saída do gerador do projeto `cep`.

```sh
mise exec -- bun run build:site ../cep/.tmp/demanda/cep-44615070041323adee77.bin
```

Sirva o conteúdo de `.pages/` por HTTP para testar localmente. Os arquivos da
demo e a base nacional ficam fora do pacote npm.

O GitHub Actions gera e publica o site quando um push na `main` altera `site/`,
`src/`, `tools/`, `package.json`, `bun.lock`, `tsconfig.json` ou o próprio workflow
[`pages.yml`](.github/workflows/pages.yml). Alterações apenas em testes ou
documentação não disparam a publicação.

O workflow lê o único arquivo `cep-*.bin` da raiz da branch `gh-pages` e valida
seu cabeçalho e hash durante o build. A base CEP1 é convertida para CEP3 e recebe um novo nome com o hash da saída. A publicação usa o artefato gerado pelo
Actions. Não é preciso enviar os arquivos da página para a branch `gh-pages`.

Após substituir o binário na `gh-pages`, o processo que publica a base pode
disparar a atualização com uma credencial com permissão de escrita em Contents
no repositório `neves/cep-client`:

```sh
gh api --method POST repos/neves/cep-client/dispatches -f event_type=cep-atualizado
```

Para republicar manualmente, selecione a branch `main` em **Actions → Publicar
demonstração → Run workflow**.

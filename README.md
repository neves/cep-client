# cep-client

Consultas de CEP e endereço no navegador por HTTP Range nos formatos `CEP3` e `range-v1`. Módulo ESM em TypeScript, sem dependências de execução. Requer `fetch`,
`DecompressionStream("gzip")` e as APIs de streams do navegador.

[Experimente a demonstração](https://neves.github.io/cep-client/) · [Base de CEPs](https://github.com/neves/cep) · [História da compressão e benchmarks](docs/compressao.md)

## Instalação

```sh
npm install cep-client
```

## Consulta exata em uma requisição

O módulo independente `cep-client/range` lê uma única página de 1.024 bytes do arquivo
nacional `range-v1.bin`, sem tabela regional nem download inicial. Use esse formato para
consultas por CEP completo. Para sugestões e buscas por endereço, use a API CEP3 descrita
abaixo.

```ts
import { criarClienteRange } from "cep-client/range";

const cliente = criarClienteRange({ url: "/range-v1.bin" });
const endereco = await cliente.buscarCep("01001-000");
console.log(endereco?.logradouro, endereco?.siafi);
```

`buscarCep` aceita oito dígitos, com hífen opcional, e retorna `null` se não encontrar o CEP.
Uma entrada inválida lança `TypeError` antes de acessar a rede. A opção `fetch` permite
personalizar o transporte. O tipo `EnderecoRange` contém `cep`, `municipio`, `uf`,
`codigoIbge`, `ddd`, `siafi`, `logradouro`, `bairro`, `complemento`, `localidade`, `unidade`,
`tipoLogradouro`, `categoria`, `latitude` e `longitude`. Campos opcionais ausentes valem
`null`. As coordenadas são aproximadas e SIAFI é numérico.

Gere o [arquivo nacional](https://github.com/neves/cep/blob/main/docs/range.md) com
`mise exec -- bun run demanda --range` no repositório `cep`. Sirva o arquivo de 256.000.000
bytes sem recompressão HTTP ou redirecionamento. Para requisições entre origens, permita
a origem da aplicação e exponha `Content-Range` com `Access-Control-Expose-Headers`.
O cliente exige status 206 e o intervalo exato. Se receber 200, cancela o corpo e lança
um erro para evitar baixar o arquivo inteiro.

## Verificar se um CEP existe

```ts
import { criarClienteExists } from "cep-client/exists";

const { exists } = criarClienteExists({ url: "/exists-60c5f55460c9e7590ad5.bin" });
await exists("01001-000"); // true
await exists("00000000"); // false
```

Para a CLI e o SDK, use a URL nacional acima. Para carregar apenas as regiões
consultadas no navegador, passe uma string com o marcador literal `{prefix}`.

```ts
const regional = criarClienteExists({
  url: "/exists-60c5f55460c9e7590ad5/{prefix}.bin",
});
await regional.exists("01001-000"); // baixa 01.bin
await regional.exists("01310-100"); // reutiliza 01.bin
await regional.exists("20040-020"); // baixa 20.bin
```

O build gera o arquivo nacional e uma pasta com o mesmo hash. Publique os arquivos
de 00 a 99 para o modo regional. Prefixos vazios têm um cabeçalho válido e retornam
`false`. Falhas de rede rejeitam a consulta e permitem nova tentativa.
Cada instância mantém em memória apenas os prefixos que já carregou.

O módulo independente `dist/exists.min.js` tem menos de 1.000 bytes sem compressão.
Use a mesma instância durante a sessão. No modo nacional, a primeira consulta válida baixa o índice
CEX1 inteiro. Chamadas simultâneas compartilham o download. As seguintes consultam
os deltas em memória com um ponto de acesso a cada 64 CEPs. Com 1.623.192 CEPs,
os dados e as duas tabelas ocupam 1.864.905 bytes, sem contar objetos do JavaScript.
A busca binária seleciona o bloco e a leitura percorre até 63 deltas.
Uma falha permite nova tentativa na próxima
consulta. Entradas fora de `00000000` ou `00000-000` geram `TypeError`.

Para medir o módulo compilado, execute `mise exec -- bun tools/benchmark-exists.ts caminho/exists.bin`.
O teste usa a mediana de nove rodadas após duas de aquecimento, sem rede, com
50.000 CEPs existentes e 50.000 ausentes. Para comparar versões, acrescente os
caminhos dos módulos JavaScript ao comando.

O build do site gera o índice. Para gerar apenas os dados de existência, execute
`mise exec -- bun run build:exists caminho/cep-<hash>.bin .tmp` com uma base CEP1.
Substitua o nome do exemplo pelo arquivo gerado. O formato CEX1 contém a assinatura
ASCII, a quantidade de CEPs em uint32 little-endian e os deltas positivos em ULEB128.

Configure o servidor para entregar a variante `.bin.br` com `Content-Encoding: br`
quando o navegador aceitar Brotli e o `.bin` original nos demais casos. Use
`Vary: Accept-Encoding` e `Cache-Control: public, max-age=31536000, immutable, no-transform`.
O cliente sempre pede a URL `.bin` e o navegador descomprime a resposta.
Em hospedagem sem negociação, sirva o `.bin` diretamente. Para outra origem, habilite CORS.

## Consulta exata em uma requisição

Para consultas isoladas de CEP, gere dez arquivos opcionais a partir do CEP3
com IBGE e DDD. O segundo argumento indica a pasta de saída.

```sh
mise exec -- bun run build:exato .pages/cep3-f4987a07b436647b47a7.bin .tmp
```

Inclua o JSON gerado no bundle da aplicação para evitar uma consulta inicial.

```ts
import { criarClienteCep } from "cep-client";
import regionais from "./exato-f4987a07b436647b47a7/config.json";

const cliente = criarClienteCep({ url: "./cep3-f4987a07b436647b47a7.bin", regionais });
await cliente.buscarCep("01001-000");
```

Publique a pasta versionada ao lado do CEP3 e ajuste a URL do JSON se necessário.
O marcador `{prefix}` representa o primeiro dígito. Mantenha configuração e arquivos
da mesma geração. O servidor deve responder com HTTP 206 e preservar os bytes
originais. Uma resposta 200 transfere o arquivo regional inteiro.

Apenas `buscarCep` usa os arquivos opcionais. Para lotes de CEPs vizinhos, prefira
o CEP3 padrão, que reutiliza os blocos de endereço. Para medir o tráfego com
respostas locais simuladas, execute `mise exec -- bun tools/medir-exato.ts caminho/cep3.bin caminho/config.json`.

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
//   codigoIbge: 3550308, ddd: 11, logradouro: "Praça da Sé", bairro: "Sé" }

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

Os métodos `buscarCep`, `sugerirCeps`, `buscarMunicipios` e `buscarEndereco` retornam
`codigoIbge` (sete dígitos) e `ddd` (dois dígitos) como números. Ambos ficam ausentes
em bases CEP3 antigas. A consulta por CEP lê os códigos no próprio índice regional.

A conversão usa `tools/municipios.json`. Para atualizar o catálogo, execute
`mise exec -- bun tools/catalogo.ts ../cep/dados/cep.sqlite` antes da conversão.
A geração falha se faltar algum município da base.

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
`bun add /caminho/cep-client-0.0.5.tgz` no projeto consumidor.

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

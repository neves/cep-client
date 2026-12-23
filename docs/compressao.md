# Como 1.623.192 CEPs cabem em 18 MB

Uma consulta a **01001-000** precisa de **1.945 bytes** em uma sessão nova com o
CEP3 desta medição. O navegador lê 16 bytes para localizar o índice, 135 para
descobrir onde está a rua e 1.794 para obter o bloco que contém a Praça da Sé.
O país inteiro ocupa 18.022.738 bytes. A diferença entre esses dois números
explica as decisões de formato.

Este documento acompanha a base nacional usada no [cliente 0.0.5](https://github.com/neves/cep-client/tree/v0.0.5).
Os tamanhos estão em bytes, com ponto como separador de milhar. Um MB equivale a
1.000.000 bytes. As medições de tráfego contam os corpos das respostas simuladas
com HTTP 206. Excluem cabeçalhos, JavaScript, HTML e latência. Os valores mudam
com a base, o catálogo municipal e a versão do compressor.

## Três perguntas que orientaram o projeto

1. **Quanto custa guardar o país?** Ordenar, eliminar repetições e compactar
   registros semelhantes reduz o arquivo.
2. **Quanto custa a primeira consulta?** Um único fluxo gzip pode ser pequeno,
   mas para ler o final seria preciso descompactar tudo que o precede. A solução
   foi comprimir blocos independentes e guardar suas posições.
3. **O que a próxima consulta reaproveita?** Uma pessoa digitando um CEP,
   um lote de endereços vizinhos e uma busca de rua em outra cidade percorrem
   partes diferentes da base. O melhor recorte depende do uso.

## 1. Do SQLite ao primeiro índice para navegador

O projeto [cep](https://github.com/neves/cep) mantém a base de origem. Muitos
endereços repetem município, UF e DDD. A [compactação do SQLite](https://github.com/neves/cep/blob/4668444/src/compactar.ts)
verifica se esses atributos são uniformes para cada código IBGE antes de
movê-los para o catálogo municipal. A tabela física de endereços usa a chave
inteira. A visão `cep` recompõe os 14 campos e o `VACUUM` recupera espaço.

Duas cópias locais com 1.623.192 registros ocupavam 174.764.032 bytes antes da
compactação e 131.432.448 bytes na base compactada. São fotografias de momentos
distintos. A contagem igual não garante conteúdo idêntico. Para isolar o efeito
da mudança de esquema, use a mesma revisão de dados e siga o
[procedimento de medição do SQLite](https://github.com/neves/cep/blob/4668444/docs/operacao.md#consulta-compacta-e-navegador).
O binário do navegador oferece uma seleção de campos e consultas. Comparar seu
tamanho diretamente com o SQLite também mistura diferenças de conteúdo e índices.

### Guardar as diferenças entre CEPs

Em ordem numérica, `01001000`, `01001001` e `01001010` viram os inteiros
1.001.000, 1.001.001 e 1.001.010. Partindo de zero, basta guardar **1.001.000,
1 e 9** e somar para recuperar a sequência. A apresentação repõe os zeros à
esquerda até completar oito dígitos.

No índice nacional do CEP1, cada diferença positiva usa sete bits de dados por
byte e um bit de continuação (ULEB128). Saltos de 1 a 127 custam um byte.
A sequência inteira ocupa 1.661.993 bytes antes do gzip e 450.777 depois.
Uma lista direta de 1.623.192 inteiros de 32 bits ocuparia 6.492.768 bytes.

Um [protótipo para o navegador](https://github.com/neves/cep/blob/4668444/src/client-side/indice.js)
agrupava os códigos pelos cinco primeiros dígitos. Há mil sufixos possíveis.
Até 62 sufixos, uma lista de inteiros de 16 bits usa no máximo 124 bytes.
Com 63, a lista passa a 126 bytes e um mapa de mil bits ocupa 125. Esse
limiar explica por que o protótipo usava duas representações em memória.

## 2. Como escolher os blocos de endereço

A busca direta parte do CEP. A inversa parte do município e, idealmente, do
bairro. Se as ruas de um bairro estiverem dispersas, ler apenas os blocos que
contêm essas ruas ainda pode exigir dezenas de pedidos.

O [experimento original de busca conjunta](https://github.com/neves/cep/blob/4668444/docs/benchmark-conjunto.md)
comparou seis alternativas na versão de dados `61a4a450df43`. As duas médias
são bytes gzip por consulta. O máximo é o número de pedidos para um bairro.

| Estratégia | Dados e índices | CEP médio | Bairro médio | Máximo |
|---|---:|---:|---:|---:|
| Município e prefixo | 13.649.264 | 6.616 | 10.830 | 30 |
| Dicionário por prefixo municipal | 14.923.397 | 7.097 | 11.580 | 30 |
| Blocos de 128 com escolha de formato | 15.499.323 | 1.106 | 5.459 | 35 |
| Até dois blocos ou cópia | 20.460.372 | 1.106 | 4.102 | 3 |
| Cópia ao poupar mais de 500 bytes ou passar de dois blocos | 32.121.662 | 1.106 | 2.680 | 3 |
| Pacote municipal e intervalos contíguos | 17.895.296 | 1.106 | 4.395 | 3 |

O dicionário fixo aumentou o custo nesse teste. A substituição de palavras por
identificadores também exige armazenar o dicionário, e o gzip já aproveita
repetições locais. A última estratégia preservou o custo médio de 1.106 bytes
por CEP e baixou o máximo de 35 para 3 pedidos por bairro em relação aos blocos
sem cópias. Duplicar mais dados chegou a reduzir a média por bairro a 2.680
bytes, ao custo de mais de 32 MB no conjunto.

Esses totais históricos excluem a página e os índices nacionais comuns às
alternativas. Foram medidos com fatias de memória, sem rede. Não se deve
subtrair esses números do tamanho de um CEP3 completo para atribuir economia
a uma mudança posterior.

## 3. CEP1 — um arquivo nacional com leituras parciais

O [gerador original](https://github.com/neves/cep/blob/4668444/src/client-side/demanda.ts)
ordena os CEPs de cada município, inclusive os que não têm logradouro. Para
cada bloco de até 128 endereços, comprime três representações em gzip e escolhe
a menor. O [leitor](../src/blocos.ts) reconhece linhas, dicionário de logradouros
e colunas. O gerador decodifica o vencedor e confere os registros.

O catálogo de bairros une blocos consecutivos. Mais de dois intervalos levam
a uma cópia compacta do bairro, chamada anexo. Se a leitura superar 5.000 bytes
com até dois intervalos, o gerador testa o anexo e só o mantém se for menor.
O anexo guarda os saltos de CEP porque seus registros podem estar dispersos.

| Parte do CEP1 de referência | Bytes | Função |
|---|---:|---|
| Cabeçalho | 24 | Assinatura, tamanho total, contagem e tamanhos dos três índices |
| Deltas nacionais em gzip | 450.777 | Recuperar os CEPs em ordem |
| Faixas municipais em gzip | 40.350 | Associar posições a municípios, inclusive faixas intercaladas |
| Posições em gzip | 39.395 | Localizar blocos, catálogos e anexos |
| Dados após os índices | 18.129.451 | Atender às consultas de endereço |
| **Total** | **18.659.997** | |

O [leitor do CEP1](../src/indice.ts) precisa dos **530.546 bytes** iniciais
antes de localizar uma rua. Depois disso, a instância já conhece o país
inteiro para sugerir CEPs. Em `01001-000`, mais 992 bytes de endereço
levam a primeira consulta a 531.538 bytes.

## 4. CEP2 — reagrupar dados para a conversão

O [conversor](../tools/cep2.ts) lê o CEP1 e reúne pares de blocos municipais
em grupos de até 256 registros. O último pode ser parcial. Os blocos atuais
guardam pares `[logradouro, bairro]` em JSON UTF-8 comprimido com gzip nível 9.
Nos anexos, o terceiro valor é o salto do CEP. Os intervalos que passaram a se
tocar após o reagrupamento são unidos. As referências usam fim exclusivo.

O cabeçalho CEP2 de 12 bytes precede uma tabela comprimida com tamanhos,
municípios e faixas nacionais. Nas faixas, os deltas usam grupos de quatro
bits codificados como caracteres imprimíveis, com indicação de continuação.
Assim cabem em strings JSON sem escapar aspas ou barras invertidas. O
[decodificador](../src/regional.ts) recompõe o valor multiplicando o
acumulador por 16 e somando o próximo grupo.

Na conversão atual, o intermediário mede **16.369.561 bytes**. Ele existe em
memória durante o build. Seu índice central ainda precisa ser aberto para
localizar os dados. O passo seguinte investe espaço em pontos de entrada
menores para o navegador.

## 5. CEP3 — localizar a rua sem abrir o índice nacional

O [gerador regional](../tools/cep3.ts) descarta o cabeçalho e a tabela central
do CEP2. Reutiliza os bytes já comprimidos dos endereços, catálogos e anexos.
Acrescenta metadados por município e índices por prefixo. Há duas maneiras de
chegar aos mesmos blocos físicos.

- **CEP e sugestões.** Cada prefixo de quatro dígitos identifica uma região.
  Os grupos informam município, UF, posição e tamanho do bloco, primeira
  linha local, deltas de CEP e, nas bases atuais, IBGE e DDD. A primeira
  diferença de cada grupo é relativa ao início da região menos um.
- **Busca inversa.** A tabela municipal aponta para os tamanhos dos blocos e
  os deltas locais. Com bairro, o cliente consulta o catálogo e lê os
  intervalos ou o anexo. Sem bairro, pode ler todos os blocos da cidade.
  A busca normalizada prioriza o nome exato da via.

### Mapa físico do arquivo atual

| Intervalo de bytes, fim exclusivo | Conteúdo |
|---|---|
| [0, 80.016) | Diretório de 10.002 entradas de 8 bytes |
| [80.016, 16.646.264) | Blocos, catálogos, anexos e metadados municipais |
| [16.646.264, 17.893.103) | Índices de prefixos não vazios |
| [17.893.103, 18.022.738) | Tabela municipal comprimida |

Cada entrada contém a assinatura ASCII `CEP3` e um deslocamento absoluto
uint32 little-endian. A entrada 10.000 aponta para a tabela municipal e a
10.001 marca o fim do arquivo. Duas posições iguais indicam região vazia.
O limite dos deslocamentos é 4.294.967.295 bytes.

### Exemplo real de uma consulta fria

O prefixo `0100` vale 100. A entrada começa em 100 × 8 = 800. Para descobrir
o início e o fim da região, o [cliente](../src/index.ts) lê duas entradas.
O cabeçalho HTTP Range inclui o último byte, por isso a posição final interna
é reduzida em um.

| Pedido para `01001-000` | Bytes | Resultado |
|---|---:|---|
| `Range: bytes=800-815` | 16 | Limites da região 0100 |
| `Range: bytes=16646264-16646398` | 135 | Grupo e posição da linha |
| `Range: bytes=7038885-7040678` | 1.794 | Bloco que inclui Praça da Sé, bairro Sé |
| **Total** | **1.945** | **99,63% menos bytes que o CEP1 neste exemplo** |

Os três pedidos dependem um do outro. O tempo de resposta pode continuar
sensível à latência da conexão. Repetir a busca e depois consultar
`01001-001` custou zero bytes adicionais no ensaio. O [cache](../src/comum.ts)
compartilha promessas em andamento e remove as que falham para permitir
nova tentativa. A reutilização depende da instância e dos blocos ainda retidos.

Na [demonstração](../site/build.ts), o build também extrai uma sequência de
10.000 indicadores de presença do diretório e a inclui no HTML. Ela permite
mostrar os próximos dígitos para prefixos curtos antes de receber o índice
regional. Essa informação ocupa espaço na página, fora do binário medido.

## 6. Como o conteúdo mudou entre versões

Mesma entrada CEP1, com hash iniciado por `44615070041323adee77`. Os
identificadores abaixo são os 20 primeiros caracteres hexadecimais do SHA-256.

| Saída | Identificador | Bytes | Mudança |
|---|---|---:|---|
| CEP1 de origem | `44615070041323adee77` | 18.659.997 | Índices nacionais |
| CEP3 com complemento | `3f8eb46ed6c2811013ee` | 19.555.248 | Índices regionais e municipais |
| CEP3 sem complemento | `327cfde078400f0484b8` | 17.917.373 | −1.637.875 bytes |
| CEP3 com IBGE e DDD, sem complemento | `f4987a07b436647b47a7` | 18.022.738 | +105.365 bytes |

O primeiro CEP3 era maior que o CEP1. A vantagem era reduzir o volume inicial.
A [remoção do complemento](https://github.com/neves/cep-client/commit/c49a7ab)
reduziu o CEP3 em **8,38%**. A contagem de uma linha por CEP, excluindo cópias
em anexos, encontrou 189.415 complementos preenchidos. Dos 54.470 textos
distintos, 38.522 apareciam uma única vez. O ganho inclui a remoção do campo
nas linhas principais e nos anexos e o efeito sobre os índices recalculados.

Essa etapa descartou informação. Ainda é possível distinguir `01001-000` e
`01001-001` pelo CEP, mas a indicação de lado ímpar ou par deixou de estar
disponível. Desde 0.0.4 o cliente ignora o campo nas bases antigas. Para
migrar, atualize o cliente antes de apontá-lo para as linhas mais curtas.

A [inclusão de IBGE e DDD](https://github.com/neves/cep-client/commit/5952354)
acrescentou cerca de 0,59%. O [catálogo](../tools/municipios.json) associa
nome e UF aos códigos. Eles aparecem por grupo regional e na tabela municipal,
evitando outra consulta durante a busca direta. Bases anteriores podem omitir
esses atributos.

## 7. Dois formatos opcionais para necessidades diferentes

### Existe ou não existe? CEX1

O [gerador de existência](../tools/exists.ts) extrai os deltas nacionais do
CEP1 e acrescenta oito bytes de assinatura e contagem. Nenhuma rua é necessária.
Um mapa de presença para os 100 milhões de códigos possíveis ocuparia
12.500.000 bytes. O CEX1 nacional ocupa **1.662.001 bytes**, ou **424.828**
na variante Brotli medida.

O [cliente de existência](../src/exists.ts) percorre os deltas uma vez e
registra o primeiro CEP e a posição seguinte a cada 64 códigos. Cada uma das
duas tabelas usa 25.363 inteiros de quatro bytes. Juntas com o arquivo
descomprimido ocupam 1.864.905 bytes, excluindo objetos do runtime.
A busca binária encontra o grupo e percorre no máximo 63 diferenças.

Para uma aplicação com usuários concentrados em poucas regiões, há 100
arquivos independentes, de `00.bin` a `99.bin`, selecionados pelos dois
primeiros dígitos. A primeira diferença parte de zero em cada arquivo.
Um prefixo vazio tem cabeçalho válido. Erro de rede e ausência de CEP têm
significados diferentes.

### Endereço em um pedido

O [gerador de consulta exata](../tools/exato.ts) divide a base pelo primeiro
dígito. Em cada região cria tantos blocos quanto o número de registros dividido
por 18, arredondado para cima. Uma [função determinística](../src/exato.ts)
distribui os CEPs entre os blocos. Cada bloco contém registros completos em
gzip nível 6, precedidos pelo comprimento em dois bytes. O maior bloco define
a largura fixa da região. Os menores recebem preenchimento.

Com a configuração incluída no aplicativo, o deslocamento é o número do bloco
multiplicado pela largura. Basta um pedido e uma verificação do CEP entre os
registros retornados. A contrapartida é o espaço dos dez arquivos adicionais:
**120.837.293 bytes**, mais 184 bytes de configuração nesta geração. Esse
conjunto é opcional e não está incluído nos 18 MB do CEP3.

## 8. O que os testes de tráfego mostram

O [ensaio de consulta exata](../tools/medir-exato.ts) usa 500 posições
distribuídas pela lista ordenada em cada cenário. Cada amostra começa com
uma instância nova. Nos cenários de repetição e vizinhança, a primeira leitura
aquece o cache e fica fora da conta. Valores médios por operação.

| Cenário | CEP3 em bytes | Pedidos CEP3 | Exato em bytes | Pedidos exato |
|---|---:|---:|---:|---:|
| CEP existente, cache frio | 2.247,36 | 3 | 1.339,86 | 1 |
| Mesmo CEP | 0 | 0 | 0 | 0 |
| Próximo CEP existente | 15,65 | 0,046 | 1.339,86 | 1 |
| CEP ausente após uma sequência | 382,31 | 2 | 1.339,86 | 1 |

**Use CEP3 para navegação e lotes próximos.** A ordenação preserva a
localidade dos endereços. **Use o modo exato para consultas isoladas** quando
eliminar duas viagens de rede justificar o armazenamento adicional. **Use CEX1
para validar existência** quando não precisar retornar endereço.

O [ensaio misto](../tools/medir.ts) compara uma implementação de referência
CEP1 ao CEP3, com um cache por cliente. Inclui buscas pontuais, sugestões,
mudanças de faixa, listagem de bairros de todos os municípios e buscas inversas.
Foram 6.747 comparações sem divergência nos campos compartilhados. A referência
já descarta o complemento e a comparação exclui IBGE e DDD.

| Acumulado do ensaio misto | Pedidos | Bytes |
|---|---:|---:|
| CEP1 | 6.046 | 3.178.199 |
| CEP3 | 12.669 | 4.456.962 |

Ao visitar o país inteiro, ler uma vez o índice nacional do CEP1 compensa.
O CEP3 distribui essa informação em várias regiões e metadados municipais.
Esse resultado limita a generalização da economia observada na primeira
consulta. As médias não são previsões de tempo de resposta de uma CDN.

## 9. Como reproduzir

Use Bun 1.5.0 e a revisão `v0.0.5` para reproduzir esta medição. Execute na
raiz do repositório. O diretório temporário evita sobrescrever saídas anteriores.

```sh
bun install --frozen-lockfile
bun run build
bun test
dir=$(mktemp -d)
origem="$dir/cep-44615070041323adee77.bin"
curl -fL https://raw.githubusercontent.com/neves/cep-client/323d2794e38fa5f11788824b7690c7e94b21b6b0/cep-44615070041323adee77.bin -o "$origem"
sha256sum "$origem"
bun run convert:cep3 "$origem" "$dir/cep3.bin"
sha256sum "$dir/cep3.bin"
bun run compare:cep3 "$origem" "$dir/cep3.bin"
bun run build:exists "$origem" "$dir"
bun run build:exato "$dir/cep3.bin" "$dir"
bun tools/medir-exato.ts "$dir/cep3.bin" "$dir/exato-f4987a07b436647b47a7/config.json"
wc -c "$dir"/exato-*/*.bin
```

A entrada está fixada na revisão `323d279` da branch de dados.
Confira os hashes antes de comparar os números.

```text
CEP1  44615070041323adee77f13bba0dc4f343f9c15b3f7f529383ca98f8e242b3f5
CEP3  f4987a07b436647b47a74f7d2cfc831f79a38ddaed7bda28fb62cc97fd5f3710
```

Para separar o custo do intermediário e dos códigos municipais, execute
no mesmo shell, mantendo a variável `origem`. O argumento `null` desativa
o catálogo apenas nessa conversão.

```sh
bun -e '
import { converter } from "./tools/cep2.ts";
import { regionalizar } from "./tools/cep3.ts";
const cep2 = await converter(await Bun.file(Bun.argv[1]).bytes());
console.log("CEP2", cep2.length);
console.log("CEP3 sem catálogo", (await regionalizar(cep2, null)).length);
console.log("CEP3 com catálogo", (await regionalizar(cep2)).length);
' "$origem"
```

Para reproduzir o efeito do complemento, execute a conversão com a mesma
entrada em cópias das revisões [0.0.3](https://github.com/neves/cep-client/tree/v0.0.3)
e [0.0.4](https://github.com/neves/cep-client/tree/v0.0.4), cada uma com
um destino novo. Compare os arquivos gerados antes de introduzir o catálogo.

## 10. Como preservar os ganhos em produção

- Sirva CEP3 e os blocos de consulta exata com suporte a Range, sem outra
  camada de compressão HTTP. O [transporte](../src/remoto.ts) valida o
  `Content-Range` e o comprimento da resposta. HTTP 200 pode baixar o arquivo
  inteiro. A instância o mantém em memória para leituras futuras.
- Para outra origem, exponha `Content-Range` via CORS. Valide o servidor com
  `curl -i -r 800-815 URL_DO_CEP3`. Espere HTTP 206 e 16 bytes de corpo.
- Para CEX1, o cliente lê o arquivo inteiro. É seguro negociar a variante
  Brotli com `Content-Encoding: br` e `Vary: Accept-Encoding`.
- Publique URLs imutáveis por hash. Mantenha a configuração regional junto
  dos arquivos da mesma geração. O [build da página](../site/build.ts)
  verifica a entrada e calcula o nome da saída. O [workflow](../.github/workflows/pages.yml)
  publica a demonstração. O pacote npm distribui o cliente separadamente.
- Ao avaliar outra estratégia, registre o hash de entrada, campos preservados,
  espaço publicado, bytes por consulta, pedidos e estado do cache. Teste
  também CEPs ausentes, zeros iniciais, municípios intercalados e a busca
  inversa. Uma economia obtida ao descartar campos precisa ser identificada
  separadamente da compressão reversível.

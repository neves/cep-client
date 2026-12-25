# Jornada do experimento Rust CEP

## Meta

Um executável único com a base embutida, consulta por CEP e JSON sem `complemento`. A meta de tamanho era ficar abaixo da metade do binário direto original, que media 18.699.912 bytes. Para comparações de execução foi preservada a versão original stripped, com 18.547.392 bytes.

## Tentativas de compactação

| Tentativa | Resultado observado | Decisão |
|---|---:|---|
| CEP3 embutido diretamente com `include_bytes!` | 18.699.912 bytes | Referência de tamanho; consultas corretas. |
| Gzip global do CEP3 | 17.283.702 bytes | Só −7,6%; os blocos de endereço já são gzip. |
| XZ nível 9 | 17.177.804 bytes | −8,1%; insuficiente. |
| Zstandard nível 19 global | 17.059.265 bytes | −8,8%; insuficiente. |
| Strip e LTO | Cerca de 18,45 MB | Código é parcela pequena do binário. |
| Static musl | 18.539.192 bytes | Não atingiu metade; ficou ligeiramente menor que o baseline direto. |
| Repetir `strip --strip-all` | Nenhuma mudança no tamanho static musl | Símbolos já tinham sido removidos pelo perfil release. |
| UPX | Não executado | O compressor não está instalado neste ambiente. |
| Brotli global nível 11 | Sem medida final | A tentativa demorou e foi interrompida; gzip, XZ e Zstandard deram medições reproduzíveis. |
| Tabela compacta com dicionários e IDs varint | 9.731.328 bytes | Ainda acima da metade; também descomprimia e percorria todos os registros por consulta. |
| ID municipal por sequência, JSON manual e `opt-level=z` | 9.162.360 bytes | −51,0% do executável inicial. A validação bateu em 20 CEPs, mas a medição mostrou 537,5 ms e 92.856 KiB de RSS. |
| Frames CEP de 100 mil e nomes em blocos independentes, sem front-coding | 9.339.240 bytes | Mediana 72,9 ms; RSS 16.792 KiB. Atende ao limite de tamanho, mas a leitura dos nomes ainda era cara. |
| Frames de nomes front-coded de 16.384 IDs | **8.939.016 bytes** | Solução atual. Mediana 8,36 ms; RSS mediano 7.796 KiB. |

O tamanho dos blocos de nomes foi comparado em 16.384, 65.536 e 262.144 IDs. Os blocos maiores reduziram os bytes comprimidos, mas aumentavam o trabalho de descompressão por consulta. Prefixar cada nome com seu prefixo comum e sufixo permitiu voltar a blocos de 16.384 IDs, manter acesso direto e reduzir o tamanho final.

Durante a primeira leitura dos deltas CEP3, caracteres imprimíveis como vírgula e `#` foram tratados incorretamente como separadores. A correção foi decodificar cada caractere como um grupo hexadecimal de quatro bits, conforme `src/regional.ts`.

## Formato final

- `cities.zst`: tabela compacta de municípios, UF, IBGE e DDD.
- `names.zst` + `names.idx`: logradouros e bairros em blocos de 16.384 IDs; cada nome guarda o tamanho do prefixo compartilhado com o nome anterior e os bytes do sufixo.
- `rows.zst` + `rows.idx`: registros em frames independentes para faixas de 100 mil CEPs. Cada sequência municipal registra seu ID uma vez; CEPs usam deltas e logradouro/bairro usam IDs.
- O runtime descomprime somente a tabela municipal, um frame de CEP e os frames de nome necessários para a resposta.

## Validação e medição

A versão atual foi comparada com a base CEP3 em 30 registros aleatórios entre `05180301` e `98220001`; todos conferiram município, UF, IBGE, DDD, logradouro e bairro. Dois CEPs ausentes retornaram o erro esperado.

Benchmarks locais: 44 execuções medidas após quatro aquecimentos, processos separados, três CEPs alternados (`01001001`, `50100001`, `86130387`). Tempo inclui criação do processo e JSON de resposta; RSS vem de `wait4`.

| Métrica | Original stripped | Compacta atual |
|---|---:|---:|
| Mediana | 4,50 ms | 8,36 ms |
| p95 | 5,27 ms | 9,20 ms |
| RSS mediano | 7.796 KiB | 7.796 KiB |
| Pico observado | 7.888 KiB | 7.808 KiB |

Os resultados variam conforme cache do sistema e máquina; representam esse ambiente local. O processo pai do benchmark não mantém a base CEP3 aberta, para que os filhos não herdem páginas da base via `fork` e contaminem a leitura de RSS.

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

## Piso mínimo em Rust (`noop`)

Para medir o custo base de tamanho e inicialização de um binário Rust neste ambiente, foi criado `examples/noop.rs` (`fn main() {}`), compilado diretamente com as mesmas flags do perfil `[profile.release]` (`rustc -C opt-level=z -C lto=yes -C codegen-units=1 -C strip=symbols -C panic=abort examples/noop.rs -o target/release/noop`).

Benchmark local: 4 aquecimentos + 44 execuções por processo separado (`fork`/`exec`/`wait4`), comparando com o `cep-lookup` em Rust (`release`) e a versão em C estática (`c-cep/cep-lookup`) no mesmo ambiente:

| Binário | Tamanho | Mediana | p95 | RSS mediano |
|---|---:|---:|---:|---:|
| Rust `noop` (`fn main() {}`) | 285.904 B (279,2 KiB) | 3,40 ms | 3,95 ms | 1.776 KiB |
| Rust `cep-lookup` (`release`) | 8.956.304 B | 4,37 ms | 4,68 ms | 3.024 KiB |
| C estático (`c-cep/cep-lookup`) | 8.694.136 B | 4,02 ms | 4,41 ms | 2.752 KiB |

- **Tempo mínimo observado (`noop`)**: 2,94 ms (máximo: 4,16 ms).
- Do tempo mediano do `cep-lookup` em Rust (**4,37 ms**), cerca de **3,40 ms (~78%)** vêm apenas do piso de criação do processo e runtime mínimo no macOS; a consulta e descompressão acrescentam menos de **1 ms**.
- Dos **8.956.304 B** do `cep-lookup`, **8.429.312 B** são dados embutidos e **285.904 B** são o piso do binário Rust mínimo, restando ~241 KB para `zstd` e o código da aplicação.

## Versão otimizada para velocidade (`fast/cep-fast`)

Em `rust-cep/fast/`, foi criada uma crate Rust **sem dependências externas** (`opt-level = 3`, `lto = true`, `codegen-units = 1`, `strip = true`, `panic = "abort"`), eliminando toda descompressão `zstd` e varredura linear em tempo de execução:

- `fast_cities.bin` (134.391 B): 5.571 municípios em registros fixos de 12 bytes, acesso **O(1)**.
- `fast_names.bin` (19.919.708 B): 694.908 logradouros e 43.729 bairros em UTF-8 plano com índice `u32`, acesso **O(1)**.
- `fast_rows.bin` (19.482.308 B): 1.623.192 registros em 1.000 faixas com layout SoA (`keys: [u32]` contíguo separado de `vals: [u64]` empacotado), permitindo busca binária com 16 chaves por cache line.

Benchmark local: 4 aquecimentos + 44 execuções por processo separado (`fork`/`exec`/`wait4`), alternando `01001001`, `50100001` e `86130387`:

| Binário | Tamanho | Mediana | p95 | RSS mediano |
|---|---:|---:|---:|---:|
| Rust `noop` (`fn main() {}`) | 285.904 B | 3,48 ms | 3,74 ms | 1.776 KiB |
| Rust `cep-fast` (sem compressão) | 40.146.080 B | 3,61 ms | 3,99 ms | 1.920 KiB |
| C estático (`c-cep/cep-lookup`) | 8.694.136 B | 4,04 ms | 4,28 ms | 2.752 KiB |
| Rust `cep-lookup` (`zstd`) | 8.956.304 B | 4,28 ms | 4,68 ms | 3.024 KiB |

O overhead acima do `noop` caiu de **+0,80 ms** (`cep-lookup` com `zstd`) para **+0,13 ms** (**−83,8%** no trabalho de consulta), e o RSS mediano caiu de **3.024 KiB** para **1.920 KiB** (**−36,5%**), pois o SO pagina apenas as páginas acessadas na busca binária. A paridade de saída foi validada em 8 casos (`01001001`, `01001-001`, `50100001`, `86130387`, `99999999`, `123`, `05180301` e `98220001`).

## Binário de existência com mapa de bits (`exists/cep-exists`)

Em `rust-cep/exists/`, foi criada uma crate Rust **sem dependências externas** (`opt-level = "z"`, `lto = true`, `codegen-units = 1`, `strip = true`, `panic = "abort"`) que retorna apenas status `0` (CEP existe) ou `1` (não existe/inválido), sem imprimir nada.

O índice `data/bitmap.bin` (**1.214.193 B / 1,158 MiB**, contra 12,5 MB de um bitmap bruto de 100M bits) usa um **bitmap exato de 3 níveis (`blk=8/512`) com rank via `popcnt`**:

- `L0` (24.416 B) + `R0` (764 B): 1 bit por bloco de 512 CEPs + checkpoint `u32` a cada 16 palavras `u64`.
- `L1` (395.984 B) + `R1` (12.376 B): apenas as palavras `u64` não vazias (1 bit por byte não vazio em `L2`) + checkpoint `u32` a cada 16 palavras `u64`.
- `L2` (780.633 B): apenas os bytes com ao menos 1 CEP existente.

Benchmark local: 4 aquecimentos + 44 execuções por processo separado (`fork`/`exec`/`wait4`), alternando `01001001`, `50100001` e `86130387`:

| Binário | Tamanho | Mediana | p95 | RSS mediano |
|---|---:|---:|---:|---:|
| Rust `noop` (`fn main() {}`) | 285.904 B | 3,35 ms | 3,56 ms | 1.776 KiB |
| Rust `cep-exists` (bitmap 3 níveis) | 1.507.968 B | 3,38 ms | 3,64 ms | 1.856 KiB |
| Rust `cep-fast` (sem compressão) | 40.146.080 B | 3,39 ms | 3,67 ms | 1.920 KiB |
| Rust `cep-lookup` (`zstd`) | 8.956.304 B | 4,19 ms | 4,50 ms | 3.024 KiB |

- Overhead de código acima do `noop`: apenas **+7.871 B** (`1.507.968 - 1.214.193 - 285.904`).
- Overhead de tempo acima do `noop`: **+0,03 ms** (praticamente no piso do sistema operacional).
- Overhead de RSS acima do `noop`: **+80 KiB**.
- Paridade de código de retorno validada contra `cep-lookup` em 13 casos (existentes, com hífen, limites `00000000`/`01001000`/`99990972`/`99999999`, inválidos e vazio).

## Comparação com C (experimento descartado)

Foram testadas versões equivalentes em C (`c-cep/cep-lookup` estático e dinâmico, e `c-cep/cep-exists`, com dados embutidos via `.incbin`). Todos os arquivos de `c-cep/` foram removidos após a comparação.

- **`cep-lookup` (com `zstd` estático):** **8.694.136 B** vs **8.956.304 B** no Rust (**−262 KiB / −2,9%**); mediana **4,02–4,04 ms** vs **4,28–4,37 ms**; RSS **2.752 KiB** vs **3.024 KiB**. A variante dinâmica (`-lzstd`) caiu para **8.522.288 B**, mas subiu para **4,47 ms** pelo custo de carregar a `dylib`.
- **`cep-exists` (bitmap 3 níveis):** **1.238.840 B** vs **1.507.968 B** no Rust (**−269 KiB / −17,8%**); mediana **3,31 ms** vs **3,65 ms** (ambos no piso de criação de processo do macOS, ~3,3–3,6 ms); RSS **1.728 KiB** vs **1.856 KiB**.
- **Conclusão:** C **não vale a pena** comparado com Rust neste projeto. Como os dados embutidos dominam o tamanho e o custo de inicialização do SO domina o tempo de execução, a troca para C traz ganhos marginais (~265 KB e fração de milissegundo) em troca de maior complexidade de build (assembly `.incbin`, `Makefile`, linkagem manual de `libzstd`) e manutenção. O projeto permanece em Rust.


# `cep` — consulta, busca e servidor REST de CEPs em Rust

Workspace Rust (`edition = 2021`, dependência única de runtime: `zstd`) com base compacta embutida no binário:

- **`crates/cep-core`**: bitmap de existência com ranking `POPCNT`, codec front-coded de nomes, lookup por CEP e prefixo, estatísticas/filtros de cidades, formatadores (`json`, `pretty`, `tsv`, `csv`) e busca textual em streaming.
- **`crates/cep-http`**: servidor HTTP/1.1 sem frameworks, pool fixo de workers com fila limitada (`sync_channel`), keep-alive, timeouts, shutdown gracioso, `ETag`/`304`, CORS opcional, `X-Content-Type-Options: nosniff`, métricas Prometheus e OpenAPI.
- **Crate raiz `cep`**: CLI unificado com servidor HTTP habilitado pela feature `http` (padrão).

## Uso via CLI

```sh
# Consulta simples e múltipla
cep 01001001
cep --pretty 01001001 87010-000
cep --tsv 01001001
cep --csv 01001001

# Verificação de existência (exit 0 se todos válidos, 1 caso contrário)
cep --exists 01001001

# Consulta por prefixo
cep --prefix 87010 --limit 20

# Entrada via stdin
cat ceps.txt | cep
cep - < ceps.txt

# Estatísticas e cidades
cep stats
cep cidades --uf PR --ddd 44 --q Maringa
cep cidades --ibge 4115200

# Busca textual com filtros (ativada por padrão)
cep search "Avenida Paulista" --uf SP --limit 10
cep search --uf PR --ddd 44 --cidade Maringa --tsv --limit 20
```

Para compilar apenas o CLI sem servidor HTTP:

```sh
cargo build --release --no-default-features
```

## Servidor REST

```sh
cep --serve --host 127.0.0.1 --port 8080 --workers 4 --cors
```

Endpoints principais:

- `GET /` — página HTML (quando `Accept: text/html`) ou metadados JSON.
- `GET /health` — status do serviço.
- `GET /metrics` — métricas no formato Prometheus (`requests`, `hits`, `misses`, `errors`, `duration_seconds`).
- `GET /cep/{cep}` e `GET /exists/{cep}` — consulta individual ou verificação de existência.
- `GET|POST /cep` e `GET|POST /exists` — consulta em lote (`?ceps=...` ou corpo texto/JSON).
- `GET /cep?prefix={p}&limit={n}` — consulta por prefixo (limite 1–1000).
- `GET /stats`, `GET /cidades` (filtros `uf`, `ddd`, `q`) e `GET /cidades/{ibge}`.
- `GET /search` — busca textual com filtros `q`, `uf`, `ddd`, `cidade`, `ibge` e `limit` (1–200).
- `GET /openapi.json` (ou `/swagger.json`) — especificação OpenAPI.

## Cobertura e Benchmarks

Requer LLVM 23 (`brew install llvm`) para ler o formato `profraw` atual:

```sh
./scripts/coverage.sh
```

O script exige **100.00%** de cobertura (regiões, funções e linhas) em `crates/cep-core/` e pelo menos **98.00%** de linhas no total.

Auditoria de dependências (`cargo-audit`):

```sh
./scripts/audit.sh
```

Benchmarks incluídos:

```sh
python3 scripts/bench_history.py
python3 scripts/bench_server.py --workers 4 --requests 1000
```

## Atualização da base

```sh
./update.sh
./update.sh /caminho/para/cep3.bin
```

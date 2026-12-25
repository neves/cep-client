# CEP lookup em Rust

O executável embute uma base compacta em Zstandard. A tabela municipal guarda município, UF, código IBGE e DDD uma vez. Logradouros e bairros têm IDs inteiros e ficam em blocos front-coded de 16.384 nomes, com prefixo comum e sufixo. Os CEPs ficam ordenados em blocos de 100 mil, com deltas e ID municipal por sequência contínua. A consulta abre apenas o bloco de CEP e os blocos dos nomes necessários.

```sh
./rust-cep/target/release/cep-lookup 01001001
```

Para regenerar os dados e recompilar o binário usando a base padrão do workspace:

```sh
./rust-cep/update.sh
```

Para usar outra base CEP3, passe o caminho como argumento:

```sh
./rust-cep/update.sh /caminho/para/cep3.bin
```

O script atualiza `rust-cep/data/` e recompila `rust-cep/target/release/cep-lookup`.

pub use cep_core::*;
pub use cep_http as server;

use std::io::Write;

pub const HELP_TEXT: &str = "\
Uso: cep [opções] <cep...>
     cep stats
     cep cidades
     cep --serve [--host <host>] [--port <port>]

Comandos:
  stats              Exibe estatísticas da base em JSON (mesmo formato de /stats)
  cidades            Lista cidades em JSON (mesmo formato de /cidades)

Opções:
  -e, --exists       Apenas verifica existência (status 0 se todos válidos, 1 se algum inválido)
  -s, --serve        Inicia o servidor REST HTTP/1.1
      --host <host>  Endereço de escuta (padrão: $HOST ou 127.0.0.1)
      --port <port>  Porta de escuta (padrão: $PORT ou 8080)
  -h, --help         Exibe esta ajuda
  -v, --version      Exibe a versão

Rotas HTTP (--serve):
  GET  /health               Status do servidor
  GET  /stats                Estatísticas da base (CEPs, municípios, UFs, atualização, versão)
  GET  /cidades              Lista cidades (codigo, ibge, municipio, uf, cepPrefixo, ceps, ddd)
  GET  /openapi.json         Schema OpenAPI 3.0.3 (alias: /swagger.json)
  GET  /cep/<cep>            Consulta um CEP
  GET  /cep?ceps=a,b         Consulta vários CEPs em lote
  POST /cep                  Consulta vários CEPs (JSON array, vírgula ou linhas)
  GET  /exists/<cep>         Verifica se um CEP existe
  GET  /exists?ceps=a,b      Verifica vários CEPs em lote
  POST /exists               Verifica vários CEPs (JSON array, vírgula ou linhas)
";

pub fn run_exists(args: &[String], stdout: &mut impl Write) -> i32 {
    if args.is_empty() {
        return 1;
    }
    let mut invalid = Vec::new();
    for arg in args {
        let ok = parse_cep(arg).map(|(n, _)| cep_exists(n)).unwrap_or(false);
        if !ok {
            invalid.extend_from_slice(arg.as_bytes());
            invalid.push(b'\n');
        }
    }
    if invalid.is_empty() {
        return 0;
    }
    let _ = stdout.write_all(&invalid);
    1
}

pub fn run_lookup(args: &[String], stdout: &mut impl Write, stderr: &mut impl Write) -> i32 {
    if args.is_empty() {
        let _ = writeln!(stderr, "CEP deve ter oito dígitos (hífen opcional)");
        return 1;
    }

    let mut cities_cache: Option<(Vec<u8>, Vec<City>)> = None;
    let mut bucket_cache: Option<(usize, Vec<u8>)> = None;
    let mut all_ok = true;

    for arg in args {
        let Some((cep, digits_buf)) = parse_cep(arg) else {
            let _ = writeln!(stdout, "{}", format_null(arg));
            all_ok = false;
            continue;
        };
        let digits = std::str::from_utf8(&digits_buf).unwrap();
        if !cep_exists(cep) {
            let _ = writeln!(stdout, "{}", format_null(digits));
            all_ok = false;
            continue;
        }

        let (dict, cities) = cities_cache.get_or_insert_with(load_cities);
        let json = format_lookup_json(dict, cities, &mut bucket_cache, cep, digits);
        let _ = writeln!(stdout, "{json}");
    }

    if all_ok { 0 } else { 1 }
}

pub fn resolve_host_port(args: &[String]) -> Result<(String, String), &'static str> {
    let mut host = std::env::var("HOST").unwrap_or_else(|_| "127.0.0.1".to_owned());
    let mut port = std::env::var("PORT").unwrap_or_else(|_| "8080".to_owned());

    let mut i = 0;
    while i < args.len() {
        let a = args[i].as_str();
        if a == "--host" {
            let Some(v) = args.get(i + 1) else {
                return Err("Falta valor para --host");
            };
            host = v.clone();
            i += 2;
        } else if let Some(v) = a.strip_prefix("--host=") {
            host = v.to_owned();
            i += 1;
        } else if a == "--port" {
            let Some(v) = args.get(i + 1) else {
                return Err("Falta valor para --port");
            };
            port = v.clone();
            i += 2;
        } else if let Some(v) = a.strip_prefix("--port=") {
            port = v.to_owned();
            i += 1;
        } else {
            return Err("Opção inválida para --serve (use --host e --port)");
        }
    }
    Ok((host, port))
}

pub fn run_cli(
    argv0: &str,
    raw_args: &[String],
    stdout: &mut impl Write,
    stderr: &mut impl Write,
) -> i32 {
    let mut exists_mode = argv0.ends_with("cep-exists");
    let mut args = raw_args;
    if let Some(first) = raw_args.first() {
        match first.as_str() {
            "-h" | "--help" => {
                let _ = stdout.write_all(HELP_TEXT.as_bytes());
                return 0;
            }
            "-v" | "--version" => {
                let _ = writeln!(stdout, "cep {VERSION}");
                return 0;
            }
            "-s" | "--serve" => {
                return match resolve_host_port(&raw_args[1..]) {
                    Ok((host, port)) => cep_http::run_server(&host, &port, stderr),
                    Err(e) => {
                        let _ = writeln!(stderr, "{e}");
                        1
                    }
                };
            }
            "-e" | "--exists" => {
                exists_mode = true;
                args = &raw_args[1..];
            }
            "stats" if !exists_mode => {
                let (dict, cities) = load_cities();
                let _ = writeln!(stdout, "{}", compute_stats_json(&dict, &cities));
                return 0;
            }
            "cidades" if !exists_mode => {
                let (dict, cities) = load_cities();
                let _ = writeln!(stdout, "{}", compute_cidades_json(&dict, &cities));
                return 0;
            }
            _ => {}
        }
    }

    if exists_mode {
        run_exists(args, stdout)
    } else {
        run_lookup(args, stdout, stderr)
    }
}

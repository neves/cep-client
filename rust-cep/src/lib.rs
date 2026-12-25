pub use cep_core::*;
#[cfg(feature = "http")]
pub use cep_http as server;

use std::io::Write;

pub const HELP_TEXT: &str = "\
Uso: cep [opções] <cep...>
     cep stats
     cep cidades [--uf <uf>] [--ddd <ddd>] [--q <texto>] [--ibge <ibge>]
     cep search [<texto>] [--uf <uf>] [--ddd <ddd>] [--cidade <nome>] [--ibge <ibge>] [--limit <n>]
     cep --prefix <prefixo> [--limit <n>]
     cep --serve [--host <host>] [--port <port>] [--cors] [--workers <n>]

Comandos:
  stats              Exibe estatísticas da base em JSON (mesmo formato de /stats)
  cidades            Lista ou filtra cidades em JSON (mesmo formato de /cidades)
  search [<texto>]   Busca textual em logradouros/bairros/cidades com filtros opcionais

Opções:
  -e, --exists       Apenas verifica existência (status 0 se todos válidos, 1 se algum inválido)
      --prefix <p>   Lista CEPs pelo prefixo numérico (ex.: --prefix 87010 --limit 20)
      --limit <n>    Limite de itens para --prefix ou search (padrão: 20/100)
      --tsv          Saída em TSV (tabulado)
      --csv          Saída em CSV
      --pretty       Saída JSON indentada
  -s, --serve        Inicia o servidor REST HTTP/1.1 (requer feature http)
      --host <host>  Endereço de escuta (padrão: $HOST ou 127.0.0.1)
      --port <port>  Porta de escuta (padrão: $PORT ou 8080)
      --cors         Habilita headers CORS (Access-Control-Allow-Origin: *)
      --workers <n>  Número de worker threads (padrão: 4)
  -h, --help         Exibe esta ajuda
  -v, --version      Exibe a versão

Entrada por stdin:
  Use `cat ceps.txt | cep` ou `cep -` para ler um CEP por linha.
";

fn next_arg<'a>(args: &'a [String], i: &mut usize, flag: &str) -> Result<&'a str, String> {
    let v = args
        .get(*i + 1)
        .ok_or_else(|| format!("Falta valor para {flag}"))?;
    *i += 2;
    Ok(v.as_str())
}

fn next_parsed<T: std::str::FromStr>(
    args: &[String],
    i: &mut usize,
    flag: &str,
) -> Result<T, String> {
    next_arg(args, i, flag)?
        .parse::<T>()
        .map_err(|_| format!("Valor inválido para {flag}"))
}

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
    run_lookup_with_format(args, OutputFormat::Json, stdout, stderr)
}

pub fn run_lookup_with_format(
    args: &[String],
    fmt: OutputFormat,
    stdout: &mut impl Write,
    stderr: &mut impl Write,
) -> i32 {
    if args.is_empty() {
        let _ = writeln!(stderr, "CEP deve ter oito dígitos (hífen opcional)");
        return 1;
    }

    let mut cities_cache: Option<(Vec<u8>, Vec<City>)> = None;
    let mut bucket_cache: Option<(usize, Vec<u8>)> = None;
    let mut all_ok = true;

    for arg in args {
        let Some((cep, digits_buf)) = parse_cep(arg) else {
            let _ = writeln!(stdout, "{}", format_null_with(arg, fmt));
            all_ok = false;
            continue;
        };
        let digits = std::str::from_utf8(&digits_buf).unwrap();
        if !cep_exists(cep) {
            let _ = writeln!(stdout, "{}", format_null_with(digits, fmt));
            all_ok = false;
            continue;
        }

        let (dict, cities) = cities_cache.get_or_insert_with(load_cities);
        let out = format_lookup_with(dict, cities, &mut bucket_cache, cep, digits, fmt);
        let _ = writeln!(stdout, "{out}");
    }

    if all_ok { 0 } else { 1 }
}

pub fn run_prefix(
    prefix: &str,
    limit: usize,
    fmt: OutputFormat,
    stdout: &mut impl Write,
    stderr: &mut impl Write,
) -> i32 {
    let Some(rows) = lookup_prefix(prefix, limit) else {
        let _ = writeln!(stderr, "Prefixo inválido: {prefix}");
        return 1;
    };
    let (dict, cities) = load_cities();
    for (cep, ci, si, hi) in rows {
        let digits = format!("{cep:08}");
        let out = format_row_fields(&dict, &cities, &digits, ci, si, hi, fmt);
        let _ = writeln!(stdout, "{out}");
    }
    0
}

pub fn run_cidades(args: &[String], stdout: &mut impl Write, stderr: &mut impl Write) -> i32 {
    let mut uf: Option<String> = None;
    let mut ddd: Option<u8> = None;
    let mut query: Option<String> = None;
    let mut ibge: Option<u32> = None;

    let mut i = 0;
    while i < args.len() {
        let res = match args[i].as_str() {
            "--uf" => next_arg(args, &mut i, "--uf").map(|v| uf = Some(v.to_owned())),
            "--ddd" => next_parsed::<u8>(args, &mut i, "--ddd").map(|v| ddd = Some(v)),
            "--q" => next_arg(args, &mut i, "--q").map(|v| query = Some(v.to_owned())),
            "--ibge" => next_parsed::<u32>(args, &mut i, "--ibge").map(|v| ibge = Some(v)),
            other => Err(format!("Opção inválida para cidades: {other}")),
        };
        if let Err(e) = res {
            let _ = writeln!(stderr, "{e}");
            return 1;
        }
    }

    let (dict, cities) = load_cities();
    let scan = scan_city_stats(cities.len());
    if uf.is_none() && ddd.is_none() && query.is_none() {
        if let Some(code) = ibge {
            return match find_cidade_by_ibge(&dict, &cities, &scan, code) {
                Some(json) => {
                    let _ = writeln!(stdout, "{json}");
                    0
                }
                None => {
                    let _ = writeln!(stderr, "Cidade IBGE {code} não encontrada");
                    1
                }
            };
        }
    }
    let filter = CityFilter {
        uf: uf.as_deref(),
        ddd,
        query: query.as_deref(),
        ibge,
    };
    let _ = writeln!(
        stdout,
        "{}",
        format_cidades_filtered(&dict, &cities, &scan, &filter)
    );
    0
}

pub fn run_search(args: &[String], stdout: &mut impl Write, stderr: &mut impl Write) -> i32 {
    let mut q_parts = Vec::new();
    let mut uf: Option<String> = None;
    let mut ddd: Option<u8> = None;
    let mut cidade: Option<String> = None;
    let mut ibge: Option<u32> = None;
    let mut lim = 20usize;
    let mut fmt = OutputFormat::Json;

    let mut i = 0;
    while i < args.len() {
        let res = match args[i].as_str() {
            "--uf" => next_arg(args, &mut i, "--uf").map(|v| uf = Some(v.to_owned())),
            "--ddd" => next_parsed::<u8>(args, &mut i, "--ddd").map(|v| ddd = Some(v)),
            "--cidade" => next_arg(args, &mut i, "--cidade").map(|v| cidade = Some(v.to_owned())),
            "--ibge" => next_parsed::<u32>(args, &mut i, "--ibge").map(|v| ibge = Some(v)),
            "--limit" => next_parsed::<usize>(args, &mut i, "--limit").map(|v| lim = v),
            "--tsv" => {
                fmt = OutputFormat::Tsv;
                i += 1;
                Ok(())
            }
            "--csv" => {
                fmt = OutputFormat::Csv;
                i += 1;
                Ok(())
            }
            "--pretty" => {
                fmt = OutputFormat::Pretty;
                i += 1;
                Ok(())
            }
            other => {
                q_parts.push(other);
                i += 1;
                Ok(())
            }
        };
        if let Err(e) = res {
            let _ = writeln!(stderr, "{e}");
            return 1;
        }
    }

    let q = q_parts.join(" ");
    let filter = SearchFilter {
        query: (!q.trim().is_empty()).then_some(q.as_str()),
        uf: uf.as_deref(),
        ddd,
        cidade: cidade.as_deref(),
        ibge,
    };
    if filter.query.is_none() && !filter.has_city_filter() {
        let _ = writeln!(
            stderr,
            "Informe um texto ou filtro (--uf, --ddd, --cidade, --ibge)"
        );
        return 1;
    }
    let (dict, cities) = load_cities();
    for item in search_ceps(&filter, &dict, &cities, lim, fmt) {
        let _ = writeln!(stdout, "{item}");
    }
    0
}

pub fn resolve_host_port(args: &[String]) -> Result<(String, String), String> {
    #[cfg(feature = "http")]
    {
        resolve_serve_args(args).map(|(h, p, _)| (h, p))
    }
    #[cfg(not(feature = "http"))]
    {
        let mut host = std::env::var("HOST").unwrap_or_else(|_| "127.0.0.1".to_owned());
        let mut port = std::env::var("PORT").unwrap_or_else(|_| "8080".to_owned());
        let mut i = 0;
        while i < args.len() {
            match args[i].as_str() {
                "--host" => host = next_arg(args, &mut i, "--host")?.to_owned(),
                "--port" => port = next_arg(args, &mut i, "--port")?.to_owned(),
                other => return Err(format!("Opção inválida para --serve: {other}")),
            }
        }
        Ok((host, port))
    }
}

#[cfg(feature = "http")]
pub fn resolve_serve_args(
    args: &[String],
) -> Result<(String, String, cep_http::ServerConfig), String> {
    let mut host = std::env::var("HOST").unwrap_or_else(|_| "127.0.0.1".to_owned());
    let mut port = std::env::var("PORT").unwrap_or_else(|_| "8080".to_owned());
    let mut cfg = cep_http::ServerConfig::default();

    let mut i = 0;
    while i < args.len() {
        let a = args[i].as_str();
        if a == "--host" {
            host = next_arg(args, &mut i, "--host")?.to_owned();
        } else if let Some(v) = a.strip_prefix("--host=") {
            host = v.to_owned();
            i += 1;
        } else if a == "--port" {
            port = next_arg(args, &mut i, "--port")?.to_owned();
        } else if let Some(v) = a.strip_prefix("--port=") {
            port = v.to_owned();
            i += 1;
        } else if a == "--cors" {
            cfg.cors = true;
            i += 1;
        } else if a == "--workers" {
            cfg.workers = next_parsed::<usize>(args, &mut i, "--workers")?.max(1);
        } else if let Some(v) = a.strip_prefix("--workers=") {
            cfg.workers = v
                .parse::<usize>()
                .map_err(|_| "Valor inválido para --workers".to_owned())?
                .max(1);
            i += 1;
        } else {
            return Err("Opção inválida para --serve (use --host, --port, --cors, --workers)".to_owned());
        }
    }
    Ok((host, port, cfg))
}

pub fn run_cli(
    argv0: &str,
    raw_args: &[String],
    stdout: &mut impl Write,
    stderr: &mut impl Write,
) -> i32 {
    let mut exists_mode = argv0.ends_with("cep-exists");
    let mut fmt = OutputFormat::Json;
    let mut prefix: Option<String> = None;
    let mut limit: Option<usize> = None;
    let mut positional: Vec<String> = Vec::new();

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
                #[cfg(feature = "http")]
                {
                    return match resolve_serve_args(&raw_args[1..]) {
                        Ok((host, port, cfg)) => {
                            cep_http::run_server_with_config(&host, &port, cfg, stderr)
                        }
                        Err(e) => {
                            let _ = writeln!(stderr, "{e}");
                            1
                        }
                    };
                }
                #[cfg(not(feature = "http"))]
                {
                    let _ = writeln!(
                        stderr,
                        "Servidor HTTP desabilitado neste build (compile com feature http)"
                    );
                    return 1;
                }
            }
            "stats" if !exists_mode => {
                let (dict, cities) = load_cities();
                let _ = writeln!(stdout, "{}", compute_stats_json(&dict, &cities));
                return 0;
            }
            "cidades" if !exists_mode => return run_cidades(&raw_args[1..], stdout, stderr),
            "search" if !exists_mode => return run_search(&raw_args[1..], stdout, stderr),
            _ => {}
        }
    }

    let mut i = 0;
    while i < raw_args.len() {
        let res = match raw_args[i].as_str() {
            "-e" | "--exists" => {
                exists_mode = true;
                i += 1;
                Ok(())
            }
            "--tsv" => {
                fmt = OutputFormat::Tsv;
                i += 1;
                Ok(())
            }
            "--csv" => {
                fmt = OutputFormat::Csv;
                i += 1;
                Ok(())
            }
            "--pretty" => {
                fmt = OutputFormat::Pretty;
                i += 1;
                Ok(())
            }
            "--prefix" => next_arg(raw_args, &mut i, "--prefix").map(|v| prefix = Some(v.to_owned())),
            "--limit" => next_parsed::<usize>(raw_args, &mut i, "--limit").map(|v| limit = Some(v)),
            other => {
                positional.push(other.to_owned());
                i += 1;
                Ok(())
            }
        };
        if let Err(e) = res {
            let _ = writeln!(stderr, "{e}");
            return 1;
        }
    }

    if let Some(p) = prefix {
        return run_prefix(&p, limit.unwrap_or(100), fmt, stdout, stderr);
    }
    if exists_mode {
        run_exists(&positional, stdout)
    } else {
        run_lookup_with_format(&positional, fmt, stdout, stderr)
    }
}

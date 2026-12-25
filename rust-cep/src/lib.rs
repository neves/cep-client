pub mod server;

use std::io::Write;

pub static BITMAP: &[u8] = include_bytes!("../data/bitmap.bin");
pub static CITIES: &[u8] = include_bytes!("../data/cities.zst");
pub static NAMES: &[u8] = include_bytes!("../data/names.zst");
pub static NAMES_INDEX: &[u8] = include_bytes!("../data/names.idx");
pub static ROWS: &[u8] = include_bytes!("../data/rows.zst");
pub static ROW_INDEX: &[u8] = include_bytes!("../data/rows.idx");

pub const VERSION: &str = env!("CARGO_PKG_VERSION");
pub const DB_UPDATED_AT: &str = env!("DB_UPDATED_AT");

pub const HELP_TEXT: &str = "\
Uso: cep [opções] <cep...>
     cep --serve [--host <host>] [--port <port>]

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

#[derive(Clone, Copy, Debug)]
pub struct Text {
    pub start: u32,
    pub len: u32,
}

#[derive(Debug)]
pub struct City {
    pub municipio: Text,
    pub uf: Text,
    pub ibge: u32,
    pub ddd: u8,
}

#[inline(always)]
pub fn u32at(data: &[u8], off: usize) -> usize {
    u32::from_le_bytes([data[off], data[off + 1], data[off + 2], data[off + 3]]) as usize
}

#[inline(always)]
fn u64at(data: &[u8], off: usize) -> u64 {
    u64::from_le_bytes([
        data[off],
        data[off + 1],
        data[off + 2],
        data[off + 3],
        data[off + 4],
        data[off + 5],
        data[off + 6],
        data[off + 7],
    ])
}

#[inline(always)]
fn rank_u64(data: &[u8], cp_base: usize, words_base: usize, word_idx: usize, bit: u32) -> usize {
    let cp = word_idx >> 4;
    let mut acc = u32at(data, cp_base + cp * 4);
    let start = cp << 4;
    for j in start..word_idx {
        acc += u64at(data, words_base + j * 8).count_ones() as usize;
    }
    let mask = (1u64 << bit) - 1;
    acc + (u64at(data, words_base + word_idx * 8) & mask).count_ones() as usize
}

#[inline(always)]
pub fn cep_exists(cep: usize) -> bool {
    let l0_count = u32at(BITMAP, 0);
    let l1_count = u32at(BITMAP, 4);
    let r0_count = u32at(BITMAP, 8);
    let r1_count = u32at(BITMAP, 12);

    let r0_base = 20;
    let r1_base = r0_base + r0_count * 4;
    let l0_base = r1_base + r1_count * 4;
    let l1_base = l0_base + l0_count * 8;
    let l2_base = l1_base + l1_count * 8;

    let b2 = (cep & 7) as u8;
    let g1 = cep >> 3;
    let b1 = (g1 & 63) as u32;
    let g0 = g1 >> 6;
    let b0 = (g0 & 63) as u32;
    let w0 = g0 >> 6;

    if w0 >= l0_count || (u64at(BITMAP, l0_base + w0 * 8) & (1u64 << b0)) == 0 {
        return false;
    }
    let l1_idx = rank_u64(BITMAP, r0_base, l0_base, w0, b0);
    if (u64at(BITMAP, l1_base + l1_idx * 8) & (1u64 << b1)) == 0 {
        return false;
    }
    let l2_idx = rank_u64(BITMAP, r1_base, l1_base, l1_idx, b1);
    (BITMAP[l2_base + l2_idx] & (1u8 << b2)) != 0
}

pub fn parse_cep(arg: &str) -> Option<(usize, [u8; 8])> {
    let mut digits = [0u8; 8];
    let mut len = 0usize;
    let mut n = 0usize;
    for &b in arg.as_bytes() {
        if b == b'-' {
            continue;
        }
        if len >= 8 || !b.is_ascii_digit() {
            return None;
        }
        digits[len] = b;
        n = n * 10 + (b - b'0') as usize;
        len += 1;
    }
    if len == 8 {
        Some((n, digits))
    } else {
        None
    }
}

pub fn varint(data: &[u8], p: &mut usize) -> usize {
    let mut n = 0usize;
    let mut shift = 0;
    loop {
        let b = data[*p];
        *p += 1;
        n |= ((b & 127) as usize) << shift;
        if b < 128 {
            return n;
        }
        shift += 7;
    }
}

pub fn read_text(data: &[u8], p: &mut usize) -> Text {
    let len = varint(data, p);
    let r = Text {
        start: *p as u32,
        len: len as u32,
    };
    *p += len;
    r
}

pub fn text(data: &[u8], r: Text) -> &str {
    std::str::from_utf8(&data[r.start as usize..r.start as usize + r.len as usize]).unwrap()
}

pub fn lookup_name(id: usize, hood: bool) -> Option<String> {
    if id == 0 {
        return None;
    }
    let street_count = u32at(NAMES_INDEX, 0);
    let hood_count = u32at(NAMES_INDEX, 4);
    let street_chunks = u32at(NAMES_INDEX, 8);
    let (count, base) = if hood {
        (hood_count, 16 + (street_chunks + 1) * 4)
    } else {
        (street_count, 16)
    };
    if id > count {
        return None;
    }
    let chunk = (id - 1) / 16384;
    let local = (id - 1) % 16384;
    let start = u32at(NAMES_INDEX, base + chunk * 4);
    let end = u32at(NAMES_INDEX, base + (chunk + 1) * 4);
    let raw = zstd::stream::decode_all(&NAMES[start..end]).unwrap();
    let mut p = 0;
    let _n = varint(&raw, &mut p);
    let mut prev = Vec::new();
    for _ in 0..=local {
        let common = varint(&raw, &mut p);
        let len = varint(&raw, &mut p);
        prev.truncate(common);
        prev.extend_from_slice(&raw[p..p + len]);
        p += len;
    }
    Some(String::from_utf8(prev).unwrap())
}

pub fn quote(s: &str) -> String {
    let mut out = String::from("\"");
    for c in s.chars() {
        match c {
            '\"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c < ' ' => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('\"');
    out
}

pub fn format_null(cep: &str) -> String {
    format!(
        "{{\"cep\":{},\"municipio\":null,\"uf\":null,\"codigoIbge\":null,\"ddd\":null,\"logradouro\":null,\"bairro\":null}}",
        quote(cep)
    )
}

pub fn load_cities() -> (Vec<u8>, Vec<City>) {
    let dict = zstd::stream::decode_all(CITIES).unwrap();
    let mut p = 0;
    let count = varint(&dict, &mut p);
    let mut cities = Vec::with_capacity(count);
    for _ in 0..count {
        let municipio = read_text(&dict, &mut p);
        let uf = read_text(&dict, &mut p);
        let ibge = varint(&dict, &mut p) as u32;
        let ddd = dict[p];
        p += 1;
        cities.push(City {
            municipio,
            uf,
            ibge,
            ddd,
        });
    }
    (dict, cities)
}

pub fn lookup_row(
    cep: usize,
    bucket_cache: &mut Option<(usize, Vec<u8>)>,
) -> Option<(usize, usize, usize)> {
    let bucket = cep / 100000;
    let start = u32at(ROW_INDEX, bucket * 4);
    let end = u32at(ROW_INDEX, (bucket + 1) * 4);
    if start == end {
        return None;
    }
    let rows: &[u8] = match bucket_cache {
        Some((b, ref data)) if *b == bucket => data.as_slice(),
        _ => {
            let decoded = zstd::stream::decode_all(&ROWS[start..end]).unwrap();
            *bucket_cache = Some((bucket, decoded));
            bucket_cache.as_ref().unwrap().1.as_slice()
        }
    };

    let mut q = 0;
    let mut number = bucket * 100000;
    let runs = varint(rows, &mut q);
    for _ in 0..runs {
        let city = varint(rows, &mut q);
        let count = varint(rows, &mut q);
        for _ in 0..count {
            number += varint(rows, &mut q);
            let street = varint(rows, &mut q);
            let hood = varint(rows, &mut q);
            if number == cep {
                return Some((city, street, hood));
            }
            if number > cep {
                return None;
            }
        }
    }
    None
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
        let (ci, si, hi) = lookup_row(cep, &mut bucket_cache).unwrap();
        let c = &cities[ci - 1];
        let logradouro = lookup_name(si, false)
            .map(|v| quote(&v))
            .unwrap_or_else(|| "null".to_owned());
        let bairro = lookup_name(hi, true)
            .map(|v| quote(&v))
            .unwrap_or_else(|| "null".to_owned());
        let _ = writeln!(
            stdout,
            "{{\"cep\":{},\"municipio\":{},\"uf\":{},\"codigoIbge\":{},\"ddd\":{},\"logradouro\":{},\"bairro\":{}}}",
            quote(digits),
            quote(text(dict, c.municipio)),
            quote(text(dict, c.uf)),
            c.ibge,
            c.ddd,
            logradouro,
            bairro
        );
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
                    Ok((host, port)) => server::run_server(&host, &port, stderr),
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
            _ => {}
        }
    }

    if exists_mode {
        run_exists(args, stdout)
    } else {
        run_lookup(args, stdout, stderr)
    }
}

use crate::codec::text;
use crate::lookup::{lookup_name, lookup_row, City};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OutputFormat {
    Json,
    Pretty,
    Tsv,
    Csv,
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

pub fn csv_field(s: &str) -> String {
    if s.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.to_owned()
    }
}

pub fn format_null(cep: &str) -> String {
    format_null_with(cep, OutputFormat::Json)
}

pub fn format_null_with(cep: &str, fmt: OutputFormat) -> String {
    match fmt {
        OutputFormat::Json => format!(
            "{{\"cep\":{},\"municipio\":null,\"uf\":null,\"codigoIbge\":null,\"ddd\":null,\"logradouro\":null,\"bairro\":null}}",
            quote(cep)
        ),
        OutputFormat::Pretty => format!(
            "{{\n  \"cep\": {},\n  \"municipio\": null,\n  \"uf\": null,\n  \"codigoIbge\": null,\n  \"ddd\": null,\n  \"logradouro\": null,\n  \"bairro\": null\n}}",
            quote(cep)
        ),
        OutputFormat::Tsv => format!("{cep}\t\t\t\t\t\t"),
        OutputFormat::Csv => format!("{},,,,,,", csv_field(cep)),
    }
}

pub fn format_row_fields(
    dict: &[u8],
    cities: &[City],
    digits: &str,
    ci: usize,
    si: usize,
    hi: usize,
    fmt: OutputFormat,
) -> String {
    let c = &cities[ci - 1];
    let municipio = text(dict, c.municipio);
    let uf = text(dict, c.uf);
    let log_opt = lookup_name(si, false);
    let bai_opt = lookup_name(hi, true);

    match fmt {
        OutputFormat::Json | OutputFormat::Pretty => {
            let logradouro = log_opt
                .as_deref()
                .map(quote)
                .unwrap_or_else(|| "null".to_owned());
            let bairro = bai_opt
                .as_deref()
                .map(quote)
                .unwrap_or_else(|| "null".to_owned());
            if fmt == OutputFormat::Json {
                format!(
                    "{{\"cep\":{},\"municipio\":{},\"uf\":{},\"codigoIbge\":{},\"ddd\":{},\"logradouro\":{},\"bairro\":{}}}",
                    quote(digits),
                    quote(municipio),
                    quote(uf),
                    c.ibge,
                    c.ddd,
                    logradouro,
                    bairro
                )
            } else {
                format!(
                    "{{\n  \"cep\": {},\n  \"municipio\": {},\n  \"uf\": {},\n  \"codigoIbge\": {},\n  \"ddd\": {},\n  \"logradouro\": {},\n  \"bairro\": {}\n}}",
                    quote(digits),
                    quote(municipio),
                    quote(uf),
                    c.ibge,
                    c.ddd,
                    logradouro,
                    bairro
                )
            }
        }
        OutputFormat::Tsv => format!(
            "{digits}\t{municipio}\t{uf}\t{}\t{}\t{}\t{}",
            c.ibge,
            c.ddd,
            log_opt.unwrap_or_default(),
            bai_opt.unwrap_or_default()
        ),
        OutputFormat::Csv => format!(
            "{},{},{},{},{},{},{}",
            csv_field(digits),
            csv_field(municipio),
            csv_field(uf),
            c.ibge,
            c.ddd,
            csv_field(&log_opt.unwrap_or_default()),
            csv_field(&bai_opt.unwrap_or_default())
        ),
    }
}

pub fn format_lookup_json(
    dict: &[u8],
    cities: &[City],
    bucket_cache: &mut Option<(usize, Vec<u8>)>,
    cep: usize,
    digits: &str,
) -> String {
    format_lookup_with(dict, cities, bucket_cache, cep, digits, OutputFormat::Json)
}

pub fn format_lookup_with(
    dict: &[u8],
    cities: &[City],
    bucket_cache: &mut Option<(usize, Vec<u8>)>,
    cep: usize,
    digits: &str,
    fmt: OutputFormat,
) -> String {
    let (ci, si, hi) = lookup_row(cep, bucket_cache).unwrap();
    format_row_fields(dict, cities, digits, ci, si, hi, fmt)
}

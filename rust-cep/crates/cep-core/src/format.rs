use crate::codec::text;
use crate::lookup::{lookup_name, lookup_row, City};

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

pub fn format_lookup_json(
    dict: &[u8],
    cities: &[City],
    bucket_cache: &mut Option<(usize, Vec<u8>)>,
    cep: usize,
    digits: &str,
) -> String {
    let (ci, si, hi) = lookup_row(cep, bucket_cache).unwrap();
    let c = &cities[ci - 1];
    let logradouro = lookup_name(si, false)
        .map(|v| quote(&v))
        .unwrap_or_else(|| "null".to_owned());
    let bairro = lookup_name(hi, true)
        .map(|v| quote(&v))
        .unwrap_or_else(|| "null".to_owned());
    format!(
        "{{\"cep\":{},\"municipio\":{},\"uf\":{},\"codigoIbge\":{},\"ddd\":{},\"logradouro\":{},\"bairro\":{}}}",
        quote(digits),
        quote(text(dict, c.municipio)),
        quote(text(dict, c.uf)),
        c.ibge,
        c.ddd,
        logradouro,
        bairro
    )
}

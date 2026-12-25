use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};

use crate::{
    cep_exists, format_null, load_cities, lookup_name, lookup_row, parse_cep, quote, text, u32at,
    varint, City, DB_UPDATED_AT, NAMES_INDEX, ROWS, ROW_INDEX, VERSION,
};

const MAX_BODY_BYTES: usize = 1024 * 1024;

pub const ROOT_JSON: &str = concat!(
    r#"{"name":"cep","version":""#,
    env!("CARGO_PKG_VERSION"),
    r#"","databaseUpdatedAt":""#,
    env!("DB_UPDATED_AT"),
    r#"","endpoints":["/health","/stats","/cidades","/cep/{cep}","/cep?ceps=a,b","/exists/{cep}","/exists?ceps=a,b","/openapi.json","/swagger.json"]}"#
);

pub const ROOT_HTML: &str = concat!(
    r#"<!doctype html><html lang="pt-BR"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><title>CEP API "#,
    env!("CARGO_PKG_VERSION"),
    r#"</title><style>body{font-family:system-ui,sans-serif;max-width:640px;margin:2rem auto;padding:0 1rem;color:#222}input,button{font-size:1rem;padding:.45rem .7rem}pre{background:#f4f4f5;padding:1rem;border-radius:6px;overflow:auto}ul{padding-left:1.2rem}a{color:#0369a1}</style></head><body><h1>CEP API "#,
    env!("CARGO_PKG_VERSION"),
    r#"</h1><p>Base atualizada em: "#,
    env!("DB_UPDATED_AT"),
    r#"</p><form onsubmit="event.preventDefault();lookup()"><input id="c" placeholder="01001-001" maxlength="9" required> <button type="submit">Consultar</button></form><pre id="out">Digite um CEP acima.</pre><h2>Endpoints</h2><ul><li><a href="/cep/01001001">/cep/01001001</a></li><li><a href="/exists/01001001">/exists/01001001</a></li><li><a href="/cidades">/cidades</a></li><li><a href="/stats">/stats</a></li><li><a href="/health">/health</a></li><li><a href="/openapi.json">/openapi.json</a> (<a href="/swagger.json">/swagger.json</a>)</li></ul><script>async function lookup(){const c=document.getElementById('c').value.trim();const r=await fetch('/cep/'+encodeURIComponent(c));const t=await r.text();try{document.getElementById('out').textContent=JSON.stringify(JSON.parse(t),null,2)}catch{document.getElementById('out').textContent=t}}</script></body></html>"#
);

pub const OPENAPI_JSON: &str = concat!(
    r##"{"openapi":"3.0.3","info":{"title":"CEP API","version":""##,
    env!("CARGO_PKG_VERSION"),
    r##"","description":"Consulta offline de CEPs brasileiros"},"paths":{"##,
    r##""/health":{"get":{"summary":"Status do servidor","responses":{"200":{"description":"OK"}}}},"##,
    r##""/stats":{"get":{"summary":"Estatísticas da base","responses":{"200":{"description":"Estatísticas","content":{"application/json":{"schema":{"$ref":"#/components/schemas/Stats"}}}}}}},"##,
    r##""/cidades":{"get":{"summary":"Lista cidades","responses":{"200":{"description":"Lista de cidades","content":{"application/json":{"schema":{"type":"array","items":{"$ref":"#/components/schemas/Cidade"}}}}}}}},"##,
    r##""/cep/{cep}":{"get":{"summary":"Consulta um CEP","parameters":[{"name":"cep","in":"path","required":true,"schema":{"type":"string"}}],"responses":{"200":{"description":"Encontrado","content":{"application/json":{"schema":{"$ref":"#/components/schemas/Cep"}}}},"400":{"description":"Inválido"},"404":{"description":"Não encontrado"}}}},"##,
    r##""/cep":{"get":{"summary":"Consulta em lote","parameters":[{"name":"ceps","in":"query","required":true,"schema":{"type":"string"}}],"responses":{"200":{"description":"Lista","content":{"application/json":{"schema":{"type":"array","items":{"$ref":"#/components/schemas/Cep"}}}}},"400":{"description":"Nenhum CEP"}}},"post":{"summary":"Consulta em lote","requestBody":{"required":true,"content":{"application/json":{"schema":{"type":"array","items":{"type":"string"}}},"text/plain":{"schema":{"type":"string"}}}},"responses":{"200":{"description":"Lista","content":{"application/json":{"schema":{"type":"array","items":{"$ref":"#/components/schemas/Cep"}}}}},"400":{"description":"Nenhum CEP"}}}},"##,
    r##""/exists/{cep}":{"get":{"summary":"Verifica existência","parameters":[{"name":"cep","in":"path","required":true,"schema":{"type":"string"}}],"responses":{"200":{"description":"Existe","content":{"application/json":{"schema":{"$ref":"#/components/schemas/Exists"}}}},"400":{"description":"Inválido"},"404":{"description":"Não existe"}}}},"##,
    r##""/exists":{"get":{"summary":"Verifica em lote","parameters":[{"name":"ceps","in":"query","required":true,"schema":{"type":"string"}}],"responses":{"200":{"description":"Lista","content":{"application/json":{"schema":{"type":"array","items":{"$ref":"#/components/schemas/Exists"}}}}},"400":{"description":"Nenhum CEP"}}},"post":{"summary":"Verifica em lote","requestBody":{"required":true,"content":{"application/json":{"schema":{"type":"array","items":{"type":"string"}}},"text/plain":{"schema":{"type":"string"}}}},"responses":{"200":{"description":"Lista","content":{"application/json":{"schema":{"type":"array","items":{"$ref":"#/components/schemas/Exists"}}}}},"400":{"description":"Nenhum CEP"}}}},"##,
    r##""/openapi.json":{"get":{"summary":"Schema OpenAPI 3.0.3","responses":{"200":{"description":"Schema JSON"}}}},"##,
    r##""/swagger.json":{"get":{"summary":"Alias de /openapi.json","responses":{"200":{"description":"Schema JSON"}}}}"##,
    r##"},"components":{"schemas":{"##,
    r##""Cep":{"type":"object","properties":{"cep":{"type":"string"},"municipio":{"type":["string","null"]},"uf":{"type":["string","null"]},"codigoIbge":{"type":["integer","null"]},"ddd":{"type":["integer","null"]},"logradouro":{"type":["string","null"]},"bairro":{"type":["string","null"]}}},"##,
    r##""Exists":{"type":"object","properties":{"cep":{"type":"string"},"exists":{"type":"boolean"}}},"##,
    r##""Cidade":{"type":"object","properties":{"codigo":{"type":"integer"},"ibge":{"type":"integer"},"municipio":{"type":"string"},"uf":{"type":"string"},"cepPrefixo":{"type":"string"},"ceps":{"type":"integer"},"ddd":{"type":"integer"}}},"##,
    r##""Stats":{"type":"object","properties":{"version":{"type":"string"},"databaseUpdatedAt":{"type":"string"},"totalCeps":{"type":"integer"},"totalCities":{"type":"integer"},"totalStates":{"type":"integer"},"totalStreets":{"type":"integer"},"totalNeighborhoods":{"type":"integer"},"cepsByState":{"type":"object"},"cepsByCity":{"type":"array","items":{"type":"object"}}}}"##,
    r##"}}}"##
);

pub struct ServerState {
    dict: Vec<u8>,
    cities: Vec<City>,
    bucket_cache: Option<(usize, Vec<u8>)>,
    stats_json: Option<String>,
    cidades_json: Option<String>,
}

impl Default for ServerState {
    fn default() -> Self {
        Self::new()
    }
}

impl ServerState {
    pub fn new() -> Self {
        let (dict, cities) = load_cities();
        Self {
            dict,
            cities,
            bucket_cache: None,
            stats_json: None,
            cidades_json: None,
        }
    }

    pub fn format_lookup(&mut self, cep: usize, digits: &str) -> String {
        let (ci, si, hi) = lookup_row(cep, &mut self.bucket_cache).unwrap();
        let c = &self.cities[ci - 1];
        let logradouro = lookup_name(si, false)
            .map(|v| quote(&v))
            .unwrap_or_else(|| "null".to_owned());
        let bairro = lookup_name(hi, true)
            .map(|v| quote(&v))
            .unwrap_or_else(|| "null".to_owned());
        format!(
            "{{\"cep\":{},\"municipio\":{},\"uf\":{},\"codigoIbge\":{},\"ddd\":{},\"logradouro\":{},\"bairro\":{}}}",
            quote(digits),
            quote(text(&self.dict, c.municipio)),
            quote(text(&self.dict, c.uf)),
            c.ibge,
            c.ddd,
            logradouro,
            bairro
        )
    }

    pub fn stats_json(&mut self) -> &str {
        if self.stats_json.is_none() {
            self.stats_json = Some(compute_stats_json(&self.dict, &self.cities));
        }
        self.stats_json.as_deref().unwrap()
    }

    pub fn cidades_json(&mut self) -> &str {
        if self.cidades_json.is_none() {
            self.cidades_json = Some(compute_cidades_json(&self.dict, &self.cities));
        }
        self.cidades_json.as_deref().unwrap()
    }
}

pub fn compute_cidades_json(dict: &[u8], cities: &[City]) -> String {
    let mut city_counts = vec![0usize; cities.len()];
    let mut city_min_cep: Vec<Option<usize>> = vec![None; cities.len()];
    let buckets = (ROW_INDEX.len() / 4) - 1;
    for b in 0..buckets {
        let start = u32at(ROW_INDEX, b * 4);
        let end = u32at(ROW_INDEX, (b + 1) * 4);
        if start == end {
            continue;
        }
        let rows = zstd::stream::decode_all(&ROWS[start..end]).unwrap();
        let mut q = 0;
        let mut number = b * 100000;
        let runs = varint(&rows, &mut q);
        for _ in 0..runs {
            let city_id = varint(&rows, &mut q);
            let cnt = varint(&rows, &mut q);
            city_counts[city_id - 1] += cnt;
            for _ in 0..cnt {
                number += varint(&rows, &mut q);
                let _ = varint(&rows, &mut q);
                let _ = varint(&rows, &mut q);
                if city_min_cep[city_id - 1].is_none() {
                    city_min_cep[city_id - 1] = Some(number);
                }
            }
        }
    }

    let mut out = String::with_capacity(512 * 1024);
    out.push('[');
    for (i, c) in cities.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        let prefix = city_min_cep[i]
            .map(|n| format!("{:05}", n / 1000))
            .unwrap_or_default();
        out.push_str(&format!(
            "{{\"codigo\":{},\"ibge\":{},\"municipio\":{},\"uf\":{},\"cepPrefixo\":{},\"ceps\":{},\"ddd\":{}}}",
            i + 1,
            c.ibge,
            quote(text(dict, c.municipio)),
            quote(text(dict, c.uf)),
            quote(&prefix),
            city_counts[i],
            c.ddd
        ));
    }
    out.push(']');
    out
}

pub fn compute_stats_json(dict: &[u8], cities: &[City]) -> String {
    let mut city_counts = vec![0usize; cities.len()];
    let mut total_ceps = 0usize;
    let buckets = (ROW_INDEX.len() / 4) - 1;
    for b in 0..buckets {
        let start = u32at(ROW_INDEX, b * 4);
        let end = u32at(ROW_INDEX, (b + 1) * 4);
        if start == end {
            continue;
        }
        let rows = zstd::stream::decode_all(&ROWS[start..end]).unwrap();
        let mut q = 0;
        let runs = varint(&rows, &mut q);
        for _ in 0..runs {
            let city_id = varint(&rows, &mut q);
            let cnt = varint(&rows, &mut q);
            city_counts[city_id - 1] += cnt;
            total_ceps += cnt;
            for _ in 0..cnt {
                let _ = varint(&rows, &mut q);
                let _ = varint(&rows, &mut q);
                let _ = varint(&rows, &mut q);
            }
        }
    }

    let mut state_counts: BTreeMap<&str, usize> = BTreeMap::new();
    for (city, &cnt) in cities.iter().zip(city_counts.iter()) {
        *state_counts.entry(text(dict, city.uf)).or_insert(0) += cnt;
    }

    let street_count = u32at(NAMES_INDEX, 0);
    let hood_count = u32at(NAMES_INDEX, 4);

    let mut out = String::with_capacity(512 * 1024);
    out.push_str("{\"version\":");
    out.push_str(&quote(VERSION));
    out.push_str(",\"databaseUpdatedAt\":");
    out.push_str(&quote(DB_UPDATED_AT));
    out.push_str(&format!(
        ",\"totalCeps\":{total_ceps},\"totalCities\":{},\"totalStates\":{},\"totalStreets\":{street_count},\"totalNeighborhoods\":{hood_count},\"cepsByState\":{{",
        cities.len(),
        state_counts.len()
    ));

    for (i, (uf, cnt)) in state_counts.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        out.push_str(&quote(uf));
        out.push(':');
        out.push_str(&cnt.to_string());
    }
    out.push_str("},\"cepsByCity\":[");

    let mut order: Vec<usize> = (0..cities.len()).collect();
    order.sort_by(|&a, &b| city_counts[b].cmp(&city_counts[a]).then_with(|| a.cmp(&b)));
    for (i, idx) in order.into_iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        let c = &cities[idx];
        out.push_str(&format!(
            "{{\"codigoIbge\":{},\"municipio\":{},\"uf\":{},\"ddd\":{},\"ceps\":{}}}",
            c.ibge,
            quote(text(dict, c.municipio)),
            quote(text(dict, c.uf)),
            c.ddd,
            city_counts[idx]
        ));
    }
    out.push_str("]}");
    out
}

pub fn parse_batch_input(raw: &str) -> Vec<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Vec::new();
    }
    // Support JSON array ["01001001","86130387"] or comma/whitespace/newline separated lists
    let slice = trimmed
        .strip_prefix('[')
        .and_then(|s| s.strip_suffix(']'))
        .unwrap_or(trimmed);
    slice
        .split(|c: char| c == ',' || c.is_whitespace())
        .map(|s| s.trim().trim_matches('"').trim_matches('\''))
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .collect()
}

fn query_ceps(query: &str) -> Vec<String> {
    for pair in query.split('&') {
        if let Some(val) = pair.strip_prefix("ceps=") {
            let decoded = val.replace("%2C", ",").replace("%2c", ",").replace('+', " ");
            return parse_batch_input(&decoded);
        }
    }
    Vec::new()
}

fn send_response(
    stream: &mut TcpStream,
    status: &str,
    content_type: &str,
    body: &str,
    head_only: bool,
    keep_alive: bool,
) -> std::io::Result<()> {
    let conn = if keep_alive { "keep-alive" } else { "close" };
    let header = format!(
        "HTTP/1.1 {status}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nConnection: {conn}\r\n\r\n",
        body.len()
    );
    stream.write_all(header.as_bytes())?;
    if !head_only && !body.is_empty() {
        stream.write_all(body.as_bytes())?;
    }
    stream.flush()
}

fn route_lookup_batch(state: &mut ServerState, ceps: &[String]) -> (&'static str, String) {
    if ceps.is_empty() {
        return ("400 Bad Request", "{\"error\":\"no ceps provided\"}".to_owned());
    }
    let mut out = String::from("[");
    for (i, arg) in ceps.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        match parse_cep(arg) {
            None => out.push_str(&format_null(arg)),
            Some((cep, digits_buf)) => {
                let digits = std::str::from_utf8(&digits_buf).unwrap();
                if !cep_exists(cep) {
                    out.push_str(&format_null(digits));
                } else {
                    out.push_str(&state.format_lookup(cep, digits));
                }
            }
        }
    }
    out.push(']');
    ("200 OK", out)
}

fn route_exists_batch(ceps: &[String]) -> (&'static str, String) {
    if ceps.is_empty() {
        return ("400 Bad Request", "{\"error\":\"no ceps provided\"}".to_owned());
    }
    let mut out = String::from("[");
    for (i, arg) in ceps.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        match parse_cep(arg) {
            None => out.push_str(&format!("{{\"cep\":{},\"exists\":false}}", quote(arg))),
            Some((cep, digits_buf)) => {
                let digits = std::str::from_utf8(&digits_buf).unwrap();
                let ex = cep_exists(cep);
                out.push_str(&format!("{{\"cep\":{},\"exists\":{ex}}}", quote(digits)));
            }
        }
    }
    out.push(']');
    ("200 OK", out)
}

fn handle_client(mut stream: TcpStream, state: &mut ServerState) {
    let _ = stream.set_nodelay(true);
    let mut buf = vec![0u8; 8192];
    let mut used = 0usize;

    loop {
        let end = loop {
            if let Some(pos) = buf[..used].windows(4).position(|w| w == b"\r\n\r\n") {
                break pos + 4;
            }
            if used == buf.len() {
                let _ = send_response(
                    &mut stream,
                    "431 Request Header Fields Too Large",
                    "application/json; charset=utf-8",
                    "{\"error\":\"headers too large\"}",
                    false,
                    false,
                );
                return;
            }
            match stream.read(&mut buf[used..]) {
                Ok(0) | Err(_) => return,
                Ok(n) => used += n,
            }
        };

        let header_bytes = buf[..end].to_vec();
        let req = match std::str::from_utf8(&header_bytes) {
            Ok(s) => s,
            Err(_) => {
                let _ = send_response(
                    &mut stream,
                    "400 Bad Request",
                    "application/json; charset=utf-8",
                    "{\"error\":\"invalid request\"}",
                    false,
                    false,
                );
                return;
            }
        };

        let mut lines = req.split("\r\n");
        let first = lines.next().unwrap_or("");
        let mut parts = first.split_whitespace();
        let method = parts.next().unwrap_or("");
        let raw_target = parts.next().unwrap_or("");
        let version = parts.next().unwrap_or("HTTP/1.1");

        let mut keep_alive = version == "HTTP/1.1";
        let mut content_len = 0usize;
        let mut wants_html = false;
        for line in lines {
            if line.len() >= 11 && line[..11].eq_ignore_ascii_case("connection:") {
                let val = line[11..].trim();
                if val.eq_ignore_ascii_case("close") {
                    keep_alive = false;
                } else if val.eq_ignore_ascii_case("keep-alive") {
                    keep_alive = true;
                }
            } else if line.len() >= 15 && line[..15].eq_ignore_ascii_case("content-length:") {
                content_len = line[15..].trim().parse::<usize>().unwrap_or(0);
            } else if line.len() >= 7 && line[..7].eq_ignore_ascii_case("accept:") {
                let val = line[7..].to_ascii_lowercase();
                if val.contains("text/html") {
                    wants_html = true;
                }
            }
        }

        if content_len > MAX_BODY_BYTES {
            let _ = send_response(
                &mut stream,
                "413 Payload Too Large",
                "application/json; charset=utf-8",
                "{\"error\":\"body too large\"}",
                false,
                false,
            );
            return;
        }

        let total_needed = end + content_len;
        if total_needed > buf.len() {
            buf.resize(total_needed, 0);
        }
        while used < total_needed {
            match stream.read(&mut buf[used..total_needed]) {
                Ok(0) | Err(_) => return,
                Ok(n) => used += n,
            }
        }
        let body_str = std::str::from_utf8(&buf[end..total_needed]).unwrap_or("");

        let (path, query) = raw_target.split_once('?').unwrap_or((raw_target, ""));
        let head_only = method == "HEAD";

        let mut content_type = "application/json; charset=utf-8";
        let (status, resp_body) = match (method, path) {
            ("GET" | "HEAD", "/") => {
                if wants_html {
                    content_type = "text/html; charset=utf-8";
                    ("200 OK", ROOT_HTML.to_owned())
                } else {
                    ("200 OK", ROOT_JSON.to_owned())
                }
            }
            ("GET" | "HEAD", "/health") => ("200 OK", "{\"status\":\"ok\"}".to_owned()),
            ("GET" | "HEAD", "/stats") => ("200 OK", state.stats_json().to_owned()),
            ("GET" | "HEAD", "/cidades") => ("200 OK", state.cidades_json().to_owned()),
            ("GET" | "HEAD", "/openapi.json" | "/swagger.json") => {
                ("200 OK", OPENAPI_JSON.to_owned())
            }
            ("GET" | "HEAD", "/cep") => route_lookup_batch(state, &query_ceps(query)),
            ("POST", "/cep") => route_lookup_batch(state, &parse_batch_input(body_str)),
            ("GET" | "HEAD", "/exists") => route_exists_batch(&query_ceps(query)),
            ("POST", "/exists") => route_exists_batch(&parse_batch_input(body_str)),
            ("GET" | "HEAD", p) if p.starts_with("/cep/") => {
                let arg = &p[5..];
                match parse_cep(arg) {
                    None => ("400 Bad Request", format_null(arg)),
                    Some((cep, digits_buf)) => {
                        let digits = std::str::from_utf8(&digits_buf).unwrap();
                        if !cep_exists(cep) {
                            ("404 Not Found", format_null(digits))
                        } else {
                            ("200 OK", state.format_lookup(cep, digits))
                        }
                    }
                }
            }
            ("GET" | "HEAD", p) if p.starts_with("/exists/") => {
                let arg = &p[8..];
                match parse_cep(arg) {
                    None => (
                        "400 Bad Request",
                        format!("{{\"cep\":{},\"exists\":false}}", quote(arg)),
                    ),
                    Some((cep, digits_buf)) => {
                        let digits = std::str::from_utf8(&digits_buf).unwrap();
                        if cep_exists(cep) {
                            ("200 OK", format!("{{\"cep\":{},\"exists\":true}}", quote(digits)))
                        } else {
                            (
                                "404 Not Found",
                                format!("{{\"cep\":{},\"exists\":false}}", quote(digits)),
                            )
                        }
                    }
                }
            }
            ("GET" | "HEAD" | "POST", _) => {
                ("404 Not Found", "{\"error\":\"not found\"}".to_owned())
            }
            _ => (
                "405 Method Not Allowed",
                "{\"error\":\"method not allowed\"}".to_owned(),
            ),
        };

        if send_response(&mut stream, status, content_type, &resp_body, head_only, keep_alive).is_err() {
            return;
        }
        if !keep_alive {
            return;
        }

        let remaining = used - total_needed;
        if remaining > 0 {
            buf.copy_within(total_needed..used, 0);
        }
        used = remaining;
    }
}

pub fn serve(listener: TcpListener) {
    let mut state = ServerState::new();
    for incoming in listener.incoming() {
        if let Ok(stream) = incoming {
            handle_client(stream, &mut state);
        }
    }
}

pub fn run_server(host: &str, port: &str, stderr: &mut impl Write) -> i32 {
    let addr = format!("{host}:{port}");
    let listener = match TcpListener::bind(&addr) {
        Ok(l) => l,
        Err(e) => {
            let _ = writeln!(stderr, "Erro ao iniciar em {addr}: {e}");
            return 1;
        }
    };
    let _ = writeln!(stderr, "cep escutando em http://{addr}");
    serve(listener);
    0
}

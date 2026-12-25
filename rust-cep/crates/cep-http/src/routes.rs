use std::io::{Read, Write};
use std::net::TcpStream;
use std::sync::atomic::Ordering;
use std::time::Instant;

use cep_core::{
    cep_exists, find_cidade_by_ibge, format_cidades_filtered, format_lookup_json, format_null,
    format_row_fields, lookup_prefix, parse_cep, quote, CityFilter, OutputFormat, SearchFilter,
};

use crate::SharedState;

const MAX_BODY_BYTES: usize = 1024 * 1024;
const DEFAULT_PREFIX_LIMIT: usize = 100;
const MAX_PREFIX_LIMIT: usize = 1000;

pub(crate) enum RespBody<'a> {
    Borrowed(&'a str),
    Owned(String),
}

impl RespBody<'_> {
    pub(crate) fn as_str(&self) -> &str {
        match self {
            RespBody::Borrowed(s) => s,
            RespBody::Owned(s) => s.as_str(),
        }
    }
}

pub(crate) struct ParsedHeaders {
    pub method: String,
    pub path: String,
    pub query: String,
    pub keep_alive: bool,
    pub content_len: usize,
    pub wants_html: bool,
    pub if_none_match: Option<String>,
}

pub(crate) struct RouteResult<'a> {
    pub status: &'static str,
    pub content_type: &'static str,
    pub body: RespBody<'a>,
    pub etag: Option<&'a str>,
    pub cache_control: Option<&'static str>,
    pub hits: u64,
    pub misses: u64,
}

impl<'a> RouteResult<'a> {
    fn json(status: &'static str, body: RespBody<'a>) -> Self {
        Self {
            status,
            content_type: "application/json; charset=utf-8",
            body,
            etag: None,
            cache_control: None,
            hits: 0,
            misses: 0,
        }
    }
}

pub fn parse_batch_input(raw: &str) -> Vec<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Vec::new();
    }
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

pub(crate) fn url_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'+' => {
                out.push(b' ');
                i += 1;
            }
            b'%' if i + 2 < bytes.len() => {
                if let Ok(b) = u8::from_str_radix(&s[i + 1..i + 3], 16) {
                    out.push(b);
                    i += 3;
                } else {
                    out.push(bytes[i]);
                    i += 1;
                }
            }
            b => {
                out.push(b);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn query_param(query: &str, key: &str) -> Option<String> {
    query
        .split('&')
        .filter_map(|pair| pair.split_once('='))
        .find(|(k, _)| *k == key)
        .map(|(_, v)| url_decode(v))
}

fn query_ceps(query: &str) -> Vec<String> {
    query_param(query, "ceps")
        .map(|v| parse_batch_input(&v))
        .unwrap_or_default()
}

pub(crate) fn parse_http_headers(req: &str) -> ParsedHeaders {
    let mut lines = req.split("\r\n");
    let first = lines.next().unwrap_or("");
    let mut parts = first.split_whitespace();
    let method = parts.next().unwrap_or("").to_owned();
    let raw_target = parts.next().unwrap_or("");
    let version = parts.next().unwrap_or("HTTP/1.1");
    let (path, query) = raw_target.split_once('?').unwrap_or((raw_target, ""));

    let mut keep_alive = version == "HTTP/1.1";
    let mut content_len = 0usize;
    let mut wants_html = false;
    let mut if_none_match = None;

    for line in lines {
        let Some((name, raw_val)) = line.split_once(':') else {
            continue;
        };
        let name = name.trim();
        let val = raw_val.trim();
        if name.eq_ignore_ascii_case("connection") {
            if val.eq_ignore_ascii_case("close") {
                keep_alive = false;
            } else if val.eq_ignore_ascii_case("keep-alive") {
                keep_alive = true;
            }
        } else if name.eq_ignore_ascii_case("content-length") {
            content_len = val.parse::<usize>().unwrap_or(0);
        } else if name.eq_ignore_ascii_case("accept") {
            if val.to_ascii_lowercase().contains("text/html") {
                wants_html = true;
            }
        } else if name.eq_ignore_ascii_case("if-none-match") {
            if_none_match = Some(val.to_owned());
        }
    }

    ParsedHeaders {
        method,
        path: path.to_owned(),
        query: query.to_owned(),
        keep_alive,
        content_len,
        wants_html,
        if_none_match,
    }
}

pub(crate) fn send_response(
    writer: &mut impl Write,
    status: &str,
    content_type: &str,
    body: &str,
    head_only: bool,
    keep_alive: bool,
    cors: bool,
    etag: Option<&str>,
    cache_control: Option<&str>,
) -> std::io::Result<()> {
    let conn = if keep_alive { "keep-alive" } else { "close" };
    write!(
        writer,
        "HTTP/1.1 {status}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nConnection: {conn}\r\nX-Content-Type-Options: nosniff\r\n",
        body.len()
    )?;
    if let Some(tag) = etag {
        write!(writer, "ETag: {tag}\r\n")?;
    }
    if let Some(cc) = cache_control {
        write!(writer, "Cache-Control: {cc}\r\n")?;
    }
    if cors {
        writer.write_all(
            b"Access-Control-Allow-Origin: *\r\n\
              Access-Control-Allow-Methods: GET, POST, HEAD, OPTIONS\r\n\
              Access-Control-Allow-Headers: Content-Type, If-None-Match\r\n",
        )?;
    }
    writer.write_all(b"\r\n")?;
    if !head_only && !body.is_empty() {
        writer.write_all(body.as_bytes())?;
    }
    writer.flush()
}

fn route_lookup_batch(
    state: &SharedState,
    bucket_cache: &mut Option<(usize, Vec<u8>)>,
    ceps: &[String],
) -> RouteResult<'static> {
    if ceps.is_empty() {
        return RouteResult::json(
            "400 Bad Request",
            RespBody::Borrowed("{\"error\":\"no ceps provided\"}"),
        );
    }
    let mut out = String::from("[");
    let mut hits = 0u64;
    let mut misses = 0u64;
    for (i, arg) in ceps.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        match parse_cep(arg) {
            None => {
                misses += 1;
                out.push_str(&format_null(arg));
            }
            Some((cep, digits_buf)) => {
                let digits = std::str::from_utf8(&digits_buf).unwrap();
                if !cep_exists(cep) {
                    misses += 1;
                    out.push_str(&format_null(digits));
                } else {
                    hits += 1;
                    out.push_str(&format_lookup_json(
                        &state.dict,
                        &state.cities,
                        bucket_cache,
                        cep,
                        digits,
                    ));
                }
            }
        }
    }
    out.push(']');
    let mut r = RouteResult::json("200 OK", RespBody::Owned(out));
    r.hits = hits;
    r.misses = misses;
    r
}

fn route_exists_batch(ceps: &[String]) -> RouteResult<'static> {
    if ceps.is_empty() {
        return RouteResult::json(
            "400 Bad Request",
            RespBody::Borrowed("{\"error\":\"no ceps provided\"}"),
        );
    }
    let mut out = String::from("[");
    let mut hits = 0u64;
    let mut misses = 0u64;
    for (i, arg) in ceps.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        match parse_cep(arg) {
            None => {
                misses += 1;
                out.push_str(&format!("{{\"cep\":{},\"exists\":false}}", quote(arg)));
            }
            Some((cep, digits_buf)) => {
                let digits = std::str::from_utf8(&digits_buf).unwrap();
                let ex = cep_exists(cep);
                if ex {
                    hits += 1;
                } else {
                    misses += 1;
                }
                out.push_str(&format!("{{\"cep\":{},\"exists\":{ex}}}", quote(digits)));
            }
        }
    }
    out.push(']');
    let mut r = RouteResult::json("200 OK", RespBody::Owned(out));
    r.hits = hits;
    r.misses = misses;
    r
}

fn route_prefix(state: &SharedState, prefix: &str, query: &str) -> RouteResult<'static> {
    let limit = query_param(query, "limit")
        .and_then(|s| s.parse::<usize>().ok())
        .unwrap_or(DEFAULT_PREFIX_LIMIT)
        .clamp(1, MAX_PREFIX_LIMIT);
    let Some(rows) = lookup_prefix(prefix, limit) else {
        return RouteResult::json(
            "400 Bad Request",
            RespBody::Borrowed("{\"error\":\"invalid prefix\"}"),
        );
    };
    let mut out = String::from("[");
    for (i, (cep, ci, si, hi)) in rows.into_iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        let digits = format!("{cep:08}");
        out.push_str(&format_row_fields(
            &state.dict,
            &state.cities,
            &digits,
            ci,
            si,
            hi,
            OutputFormat::Json,
        ));
    }
    out.push(']');
    RouteResult::json("200 OK", RespBody::Owned(out))
}

/// Pure route dispatcher separated from socket I/O for straightforward unit testing.
pub(crate) fn dispatch_request<'a>(
    state: &'a SharedState,
    bucket_cache: &mut Option<(usize, Vec<u8>)>,
    hdr: &ParsedHeaders,
    body_str: &str,
) -> RouteResult<'a> {
    let method = hdr.method.as_str();
    let path = hdr.path.as_str();
    let query = hdr.query.as_str();

    match (method, path) {
        ("GET" | "HEAD", "/") => {
            let (content_type, body, etag) = if hdr.wants_html {
                (
                    "text/html; charset=utf-8",
                    RespBody::Borrowed(state.root_html.as_str()),
                    Some(state.root_html_etag.as_str()),
                )
            } else {
                (
                    "application/json; charset=utf-8",
                    RespBody::Borrowed(state.root_json.as_str()),
                    Some(state.root_etag.as_str()),
                )
            };
            RouteResult {
                status: "200 OK",
                content_type,
                body,
                etag,
                cache_control: Some("public, max-age=3600"),
                hits: 0,
                misses: 0,
            }
        }
        ("GET" | "HEAD", "/health") => {
            RouteResult::json("200 OK", RespBody::Borrowed("{\"status\":\"ok\"}"))
        }
        ("GET" | "HEAD", "/metrics") => RouteResult {
            status: "200 OK",
            content_type: "text/plain; version=0.0.4; charset=utf-8",
            body: RespBody::Owned(state.metrics.format_prometheus()),
            etag: None,
            cache_control: None,
            hits: 0,
            misses: 0,
        },
        ("GET" | "HEAD", "/stats") => {
            let b = state.stats_bundle();
            RouteResult {
                status: "200 OK",
                content_type: "application/json; charset=utf-8",
                body: RespBody::Borrowed(&b.stats_json),
                etag: Some(&b.stats_etag),
                cache_control: Some("public, max-age=3600"),
                hits: 0,
                misses: 0,
            }
        }
        ("GET" | "HEAD", "/cidades") => {
            let uf = query_param(query, "uf");
            let ddd = query_param(query, "ddd").and_then(|v| v.parse::<u8>().ok());
            let q = query_param(query, "q");
            let b = state.stats_bundle();
            if uf.is_none() && ddd.is_none() && q.is_none() {
                RouteResult {
                    status: "200 OK",
                    content_type: "application/json; charset=utf-8",
                    body: RespBody::Borrowed(&b.cidades_json),
                    etag: Some(&b.cidades_etag),
                    cache_control: Some("public, max-age=3600"),
                    hits: 0,
                    misses: 0,
                }
            } else {
                let filter = CityFilter {
                    uf: uf.as_deref(),
                    ddd,
                    query: q.as_deref(),
                    ibge: None,
                };
                RouteResult::json(
                    "200 OK",
                    RespBody::Owned(format_cidades_filtered(
                        &state.dict,
                        &state.cities,
                        &b.scan,
                        &filter,
                    )),
                )
            }
        }
        ("GET" | "HEAD", p) if p.starts_with("/cidades/") => match p[9..].parse::<u32>() {
            Err(_) => RouteResult::json(
                "400 Bad Request",
                RespBody::Borrowed("{\"error\":\"invalid ibge\"}"),
            ),
            Ok(ibge) => {
                let b = state.stats_bundle();
                match find_cidade_by_ibge(&state.dict, &state.cities, &b.scan, ibge) {
                    Some(json) => {
                        let mut r = RouteResult::json("200 OK", RespBody::Owned(json));
                        r.hits = 1;
                        r
                    }
                    None => {
                        let mut r = RouteResult::json(
                            "404 Not Found",
                            RespBody::Borrowed("{\"error\":\"not found\"}"),
                        );
                        r.misses = 1;
                        r
                    }
                }
            }
        },
        ("GET" | "HEAD", "/openapi.json" | "/swagger.json") => RouteResult {
            status: "200 OK",
            content_type: "application/json; charset=utf-8",
            body: RespBody::Borrowed(&state.openapi_json),
            etag: Some(&state.openapi_etag),
            cache_control: Some("public, max-age=3600"),
            hits: 0,
            misses: 0,
        },
        ("GET" | "HEAD", "/cep") => {
            if let Some(prefix) = query_param(query, "prefix") {
                route_prefix(state, &prefix, query)
            } else {
                route_lookup_batch(state, bucket_cache, &query_ceps(query))
            }
        }
        ("POST", "/cep") => {
            route_lookup_batch(state, bucket_cache, &parse_batch_input(body_str))
        }
        ("GET" | "HEAD", "/exists") => route_exists_batch(&query_ceps(query)),
        ("POST", "/exists") => route_exists_batch(&parse_batch_input(body_str)),
        ("GET" | "HEAD", "/search") => {
            let q = query_param(query, "q");
            let uf = query_param(query, "uf");
            let ddd = query_param(query, "ddd").and_then(|s| s.parse::<u8>().ok());
            let cidade = query_param(query, "cidade");
            let ibge = query_param(query, "ibge").and_then(|s| s.parse::<u32>().ok());
            let limit = query_param(query, "limit")
                .and_then(|s| s.parse::<usize>().ok())
                .unwrap_or(20)
                .clamp(1, 200);
            let filter = SearchFilter {
                query: q.as_deref().filter(|s| !s.trim().is_empty()),
                uf: uf.as_deref().filter(|s| !s.trim().is_empty()),
                ddd,
                cidade: cidade.as_deref().filter(|s| !s.trim().is_empty()),
                ibge,
            };
            if filter.query.is_none() && !filter.has_city_filter() {
                RouteResult::json(
                    "400 Bad Request",
                    RespBody::Borrowed("{\"error\":\"missing q or filter parameter\"}"),
                )
            } else {
                let items = cep_core::search_ceps(
                    &filter,
                    &state.dict,
                    &state.cities,
                    limit,
                    OutputFormat::Json,
                );
                RouteResult::json("200 OK", RespBody::Owned(format!("[{}]", items.join(","))))
            }
        }
        ("GET" | "HEAD", p) if p.starts_with("/cep/") => {
            let arg = &p[5..];
            match parse_cep(arg) {
                None => {
                    let mut r =
                        RouteResult::json("400 Bad Request", RespBody::Owned(format_null(arg)));
                    r.misses = 1;
                    r
                }
                Some((cep, digits_buf)) => {
                    let digits = std::str::from_utf8(&digits_buf).unwrap();
                    if !cep_exists(cep) {
                        let mut r = RouteResult::json(
                            "404 Not Found",
                            RespBody::Owned(format_null(digits)),
                        );
                        r.misses = 1;
                        r
                    } else {
                        let mut r = RouteResult::json(
                            "200 OK",
                            RespBody::Owned(format_lookup_json(
                                &state.dict,
                                &state.cities,
                                bucket_cache,
                                cep,
                                digits,
                            )),
                        );
                        r.hits = 1;
                        r
                    }
                }
            }
        }
        ("GET" | "HEAD", p) if p.starts_with("/exists/") => {
            let arg = &p[8..];
            match parse_cep(arg) {
                None => {
                    let mut r = RouteResult::json(
                        "400 Bad Request",
                        RespBody::Owned(format!("{{\"cep\":{},\"exists\":false}}", quote(arg))),
                    );
                    r.misses = 1;
                    r
                }
                Some((cep, digits_buf)) => {
                    let digits = std::str::from_utf8(&digits_buf).unwrap();
                    let ex = cep_exists(cep);
                    let mut r = RouteResult::json(
                        if ex { "200 OK" } else { "404 Not Found" },
                        RespBody::Owned(format!("{{\"cep\":{},\"exists\":{ex}}}", quote(digits))),
                    );
                    if ex {
                        r.hits = 1;
                    } else {
                        r.misses = 1;
                    }
                    r
                }
            }
        }
        ("GET" | "HEAD" | "POST", _) => {
            RouteResult::json("404 Not Found", RespBody::Borrowed("{\"error\":\"not found\"}"))
        }
        _ => RouteResult::json(
            "405 Method Not Allowed",
            RespBody::Borrowed("{\"error\":\"method not allowed\"}"),
        ),
    }
}

pub fn handle_client(
    stream: TcpStream,
    state: &SharedState,
    bucket_cache: &mut Option<(usize, Vec<u8>)>,
) {
    let _ = stream.set_nodelay(true);
    let _ = stream.set_read_timeout(Some(state.timeout));
    let _ = stream.set_write_timeout(Some(state.timeout));
    serve_stream(stream, state, bucket_cache);
}

pub(crate) fn serve_stream(
    mut stream: impl Read + Write,
    state: &SharedState,
    bucket_cache: &mut Option<(usize, Vec<u8>)>,
) {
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
                    state.cors,
                    None,
                    None,
                );
                return;
            }
            match stream.read(&mut buf[used..]) {
                Ok(0) | Err(_) => return,
                Ok(n) => used += n,
            }
        };

        let t0 = Instant::now();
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
                    state.cors,
                    None,
                    None,
                );
                return;
            }
        };

        let hdr = parse_http_headers(req);
        if hdr.content_len > MAX_BODY_BYTES {
            let _ = send_response(
                &mut stream,
                "413 Payload Too Large",
                "application/json; charset=utf-8",
                "{\"error\":\"body too large\"}",
                false,
                false,
                state.cors,
                None,
                None,
            );
            return;
        }

        let total_needed = end + hdr.content_len;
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

        if hdr.method == "OPTIONS" && state.cors {
            let _ = send_response(
                &mut stream,
                "204 No Content",
                "text/plain; charset=utf-8",
                "",
                true,
                hdr.keep_alive,
                true,
                None,
                None,
            );
            if !hdr.keep_alive {
                return;
            }
            compact_buf(&mut buf, &mut used, total_needed);
            continue;
        }

        let result = dispatch_request(state, bucket_cache, &hdr, body_str);
        let head_only = hdr.method == "HEAD";
        let not_modified = matches!(
            (result.status, result.etag, hdr.if_none_match.as_deref()),
            ("200 OK", Some(tag), Some(inm)) if inm == tag || inm == "*"
        );
        let (final_status, final_body) = if not_modified {
            ("304 Not Modified", "")
        } else {
            (result.status, result.body.as_str())
        };

        state.metrics.requests.fetch_add(1, Ordering::Relaxed);
        if result.hits > 0 {
            state.metrics.hits.fetch_add(result.hits, Ordering::Relaxed);
        }
        if result.misses > 0 {
            state
                .metrics
                .misses
                .fetch_add(result.misses, Ordering::Relaxed);
        }
        if final_status.starts_with('4') || final_status.starts_with('5') {
            state.metrics.errors.fetch_add(1, Ordering::Relaxed);
        }
        state
            .metrics
            .duration_us
            .fetch_add(t0.elapsed().as_micros() as u64, Ordering::Relaxed);

        if send_response(
            &mut stream,
            final_status,
            result.content_type,
            final_body,
            head_only || not_modified,
            hdr.keep_alive,
            state.cors,
            result.etag,
            result.cache_control,
        )
        .is_err()
        {
            return;
        }
        if !hdr.keep_alive {
            return;
        }

        compact_buf(&mut buf, &mut used, total_needed);
    }
}

fn compact_buf(buf: &mut [u8], used: &mut usize, consumed: usize) {
    let remaining = *used - consumed;
    if remaining > 0 {
        buf.copy_within(consumed..*used, 0);
    }
    *used = remaining;
}

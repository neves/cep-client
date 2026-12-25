use std::io::{Read, Write};
use std::net::TcpStream;

use cep_core::{cep_exists, format_null, parse_cep, quote};

use crate::ServerState;

const MAX_BODY_BYTES: usize = 1024 * 1024;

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
        return (
            "400 Bad Request",
            "{\"error\":\"no ceps provided\"}".to_owned(),
        );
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
        return (
            "400 Bad Request",
            "{\"error\":\"no ceps provided\"}".to_owned(),
        );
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

pub fn handle_client(mut stream: TcpStream, state: &mut ServerState) {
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
                    ("200 OK", state.root_html.clone())
                } else {
                    ("200 OK", state.root_json.clone())
                }
            }
            ("GET" | "HEAD", "/health") => ("200 OK", "{\"status\":\"ok\"}".to_owned()),
            ("GET" | "HEAD", "/stats") => ("200 OK", state.stats_json().to_owned()),
            ("GET" | "HEAD", "/cidades") => ("200 OK", state.cidades_json().to_owned()),
            ("GET" | "HEAD", "/openapi.json" | "/swagger.json") => {
                ("200 OK", state.openapi_json.clone())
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
                            (
                                "200 OK",
                                format!("{{\"cep\":{},\"exists\":true}}", quote(digits)),
                            )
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

        if send_response(
            &mut stream,
            status,
            content_type,
            &resp_body,
            head_only,
            keep_alive,
        )
        .is_err()
        {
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

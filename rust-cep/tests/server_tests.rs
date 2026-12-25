#![cfg(feature = "http")]

use cep::server::{
    compute_stats_json, parse_batch_input, run_server_with_config, serve_until, ServerConfig,
};
use cep::{load_cities, resolve_host_port, resolve_serve_args, run_cli, DB_UPDATED_AT, VERSION};
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::thread;

fn s(vals: &[&str]) -> Vec<String> {
    vals.iter().map(|v| (*v).to_owned()).collect()
}

fn http_req_bytes(addr: std::net::SocketAddr, raw: &[u8]) -> (u16, String, String) {
    let mut stream = TcpStream::connect(addr).expect("connect");
    stream.write_all(raw).expect("write");
    stream.flush().expect("flush");
    let mut resp = Vec::new();
    match stream.read_to_end(&mut resp) {
        Ok(_) => {}
        Err(e) if e.kind() == std::io::ErrorKind::ConnectionReset && !resp.is_empty() => {}
        Err(e) => panic!("read: {e:?}"),
    }
    let text = String::from_utf8(resp).expect("utf8");
    let (head, body) = text.split_once("\r\n\r\n").expect("http split");
    let status: u16 = head
        .lines()
        .next()
        .unwrap()
        .split_whitespace()
        .nth(1)
        .unwrap()
        .parse()
        .unwrap();
    (status, head.to_owned(), body.to_owned())
}

fn http_req_full(addr: std::net::SocketAddr, raw: &str) -> (u16, String, String) {
    http_req_bytes(addr, raw.as_bytes())
}

fn http_req(addr: std::net::SocketAddr, raw: &str) -> (u16, String) {
    let (st, _, body) = http_req_full(addr, raw);
    (st, body)
}

#[test]
fn host_port_and_serve_config_parsing() {
    std::env::remove_var("HOST");
    std::env::remove_var("PORT");
    assert_eq!(
        resolve_host_port(&s(&[])),
        Ok(("127.0.0.1".into(), "8080".into()))
    );
    assert_eq!(
        resolve_host_port(&s(&["--host", "0.0.0.0", "--port", "9090"])),
        Ok(("0.0.0.0".into(), "9090".into()))
    );
    assert_eq!(
        resolve_host_port(&s(&["--host=::1", "--port=3000"])),
        Ok(("::1".into(), "3000".into()))
    );
    let (_, _, cfg) =
        resolve_serve_args(&s(&["--cors", "--workers", "2"])).expect("cors+workers");
    assert!(cfg.cors);
    assert_eq!(cfg.workers, 2);
    let (_, _, cfg) = resolve_serve_args(&s(&["--workers=3"])).expect("workers=");
    assert_eq!(cfg.workers, 3);

    assert!(resolve_host_port(&s(&["--host"])).is_err());
    assert!(resolve_host_port(&s(&["--port"])).is_err());
    assert!(resolve_serve_args(&s(&["--workers", "abc"])).is_err());
    assert!(resolve_serve_args(&s(&["--workers=abc"])).is_err());
    assert!(resolve_host_port(&s(&["--bogus"])).is_err());

    let mut out = Vec::new();
    let mut err = Vec::new();
    assert_eq!(
        run_cli("cep", &s(&["--serve", "--bogus"]), &mut out, &mut err),
        1
    );
    assert!(!err.is_empty());

    // Bind error path
    let mut err = Vec::new();
    assert_eq!(
        run_server_with_config("999.999.999.999", "0", ServerConfig::default(), &mut err),
        1
    );
    assert!(!err.is_empty());
}

#[test]
fn batch_input_formats() {
    assert!(parse_batch_input("   ").is_empty());
    assert_eq!(
        parse_batch_input("01001001,86130387"),
        s(&["01001001", "86130387"])
    );
    assert_eq!(
        parse_batch_input("[\"01001001\", \"86130387\"]"),
        s(&["01001001", "86130387"])
    );
    assert_eq!(
        parse_batch_input("01001001\n50100001\t86130387"),
        s(&["01001001", "50100001", "86130387"])
    );
}

#[test]
fn stats_json_has_expected_counts_and_metadata() {
    let (dict, cities) = load_cities();
    let raw = compute_stats_json(&dict, &cities);
    let val: serde_json::Value = serde_json::from_str(&raw).expect("valid stats json");

    assert_eq!(val["version"], VERSION);
    assert_eq!(val["databaseUpdatedAt"], DB_UPDATED_AT);
    assert_eq!(val["totalCeps"], 1_623_192);
    assert_eq!(val["totalCities"], cities.len());
    assert_eq!(val["totalStates"], 27);
    assert_eq!(val["cepsByState"].as_object().unwrap().len(), 27);
    assert_eq!(val["cepsByCity"].as_array().unwrap().len(), cities.len());
    let top = &val["cepsByCity"][0];
    assert!(top["ceps"].as_u64().unwrap() > 0);
}

#[test]
fn live_server_routes_and_features() {
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Arc;
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
    let addr = listener.local_addr().expect("addr");
    let cfg = ServerConfig {
        cors: true,
        workers: 2,
        timeout_secs: 5,
    };
    let shutdown = Arc::new(AtomicBool::new(false));
    let s_flag = Arc::clone(&shutdown);
    let handle = thread::spawn(move || serve_until(listener, cfg, s_flag));

    // Root JSON + ETag + 304 + CORS
    let (st, head, body) =
        http_req_full(addr, "GET / HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n");
    assert_eq!(st, 200);
    assert!(head.contains("Access-Control-Allow-Origin: *"));
    assert!(head.contains("Cache-Control: public, max-age=3600"));
    assert!(head.contains("X-Content-Type-Options: nosniff"));
    let etag = head
        .lines()
        .find_map(|l| l.strip_prefix("ETag: "))
        .expect("etag")
        .to_owned();
    let root: serde_json::Value = serde_json::from_str(&body).unwrap();
    assert_eq!(root["name"], "cep");
    assert_eq!(root["version"], VERSION);

    let (st, _, body304) = http_req_full(
        addr,
        &format!("GET / HTTP/1.1\r\nHost: x\r\nIf-None-Match: {etag}\r\nConnection: close\r\n\r\n"),
    );
    assert_eq!(st, 304);
    assert!(body304.is_empty());

    // OPTIONS preflight (close and keep-alive)
    let (st, head, _) = http_req_full(
        addr,
        "OPTIONS /cep/01001001 HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n",
    );
    assert_eq!(st, 204);
    assert!(head.contains("Access-Control-Allow-Origin: *"));

    let (st, _) = http_req(
        addr,
        "OPTIONS /cep/01001001 HTTP/1.1\r\nHost: x\r\nConnection: keep-alive\r\n\r\nGET /health HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n",
    );
    assert_eq!(st, 204);

    // Keep-alive pipelined requests
    let (st, _) = http_req(
        addr,
        "GET /health HTTP/1.1\r\nHost: x\r\nConnection: keep-alive\r\n\r\nGET /health HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n",
    );
    assert_eq!(st, 200);

    // Root HTML
    let (st, body) = http_req(
        addr,
        "GET / HTTP/1.1\r\nHost: x\r\nAccept: text/html,application/xhtml+xml\r\nConnection: close\r\n\r\n",
    );
    assert_eq!(st, 200);
    assert!(body.starts_with("<!doctype html>"));

    // /cep/{cep} & HEAD
    let (st, body) = http_req(addr, "GET /cep/01001001 HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n");
    assert_eq!(st, 200);
    assert!(body.contains("\"Praça da Sé\""));

    let (st, body) = http_req(addr, "HEAD /cep/01001001 HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n");
    assert_eq!(st, 200);
    assert!(body.is_empty());

    let (st, _) = http_req(addr, "GET /cep/99999999 HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n");
    assert_eq!(st, 404);
    let (st, _) = http_req(addr, "GET /cep/123 HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n");
    assert_eq!(st, 400);

    // /cep?prefix=... & invalid prefix
    let (st, body) = http_req(
        addr,
        "GET /cep?prefix=01001&limit=3 HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n",
    );
    assert_eq!(st, 200);
    assert_eq!(serde_json::from_str::<serde_json::Value>(&body).unwrap().as_array().unwrap().len(), 3);

    let (st, _) = http_req(
        addr,
        "GET /cep?prefix=abc HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n",
    );
    assert_eq!(st, 400);

    // /exists/{cep}
    let (st, body) = http_req(addr, "GET /exists/01001001 HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n");
    assert_eq!(st, 200);
    assert_eq!(body, "{\"cep\":\"01001001\",\"exists\":true}");
    let (st, _) = http_req(addr, "GET /exists/99999999 HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n");
    assert_eq!(st, 404);
    let (st, _) = http_req(addr, "GET /exists/123 HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n");
    assert_eq!(st, 400);

    // Batch lookup & exists (GET + POST + empty 400 + URL decode)
    let (st, body) = http_req(
        addr,
        "GET /cep?ceps=01001001%2C99999999%2C123+%ZZ HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n",
    );
    assert_eq!(st, 200);
    assert!(serde_json::from_str::<serde_json::Value>(&body).unwrap().as_array().unwrap().len() >= 3);

    let (st, _) = http_req(addr, "GET /cep HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n");
    assert_eq!(st, 400);

    let post_body = "[\"01001001\",\"86130387\"]";
    let (st, body) = http_req(
        addr,
        &format!(
            "POST /cep HTTP/1.1\r\nHost: x\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{post_body}",
            post_body.len()
        ),
    );
    assert_eq!(st, 200);
    assert_eq!(serde_json::from_str::<serde_json::Value>(&body).unwrap().as_array().unwrap().len(), 2);

    let (st, body) = http_req(
        addr,
        "GET /exists?ceps=01001001,99999999,abc HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n",
    );
    assert_eq!(st, 200);
    assert_eq!(serde_json::from_str::<serde_json::Value>(&body).unwrap().as_array().unwrap().len(), 3);

    let (st, _) = http_req(addr, "GET /exists HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n");
    assert_eq!(st, 400);

    let ex_body = "01001001\n99999999\nabc";
    let (st, body) = http_req(
        addr,
        &format!(
            "POST /exists HTTP/1.1\r\nHost: x\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{ex_body}",
            ex_body.len()
        ),
    );
    assert_eq!(st, 200);
    assert_eq!(serde_json::from_str::<serde_json::Value>(&body).unwrap().as_array().unwrap().len(), 3);

    // /stats & /cidades (unfiltered, filtered, invalid ibge, not found)
    let (st, body) = http_req(addr, "GET /stats HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n");
    assert_eq!(st, 200);
    assert_eq!(serde_json::from_str::<serde_json::Value>(&body).unwrap()["totalCeps"], 1_623_192);

    let (st, body) = http_req(addr, "GET /cidades HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n");
    assert_eq!(st, 200);
    assert_eq!(serde_json::from_str::<serde_json::Value>(&body).unwrap().as_array().unwrap().len(), 5571);

    let (st, body) = http_req(
        addr,
        "GET /cidades?uf=PR&ddd=44&q=maringa HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n",
    );
    assert_eq!(st, 200);
    assert_eq!(serde_json::from_str::<serde_json::Value>(&body).unwrap()[0]["ibge"], 4_115_200);

    let (st, body) = http_req(addr, "GET /cidades/3550308 HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n");
    assert_eq!(st, 200);
    assert_eq!(serde_json::from_str::<serde_json::Value>(&body).unwrap()["municipio"], "São Paulo");
    let (st, _) = http_req(addr, "GET /cidades/abc HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n");
    assert_eq!(st, 400);
    let (st, _) = http_req(addr, "GET /cidades/9999999 HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n");
    assert_eq!(st, 404);

    // /metrics
    let (st, body) = http_req(addr, "GET /metrics HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n");
    assert_eq!(st, 200);
    assert!(body.contains("cep_http_requests_total"));

    // /search with filters & missing params
    let (st, body) = http_req(
        addr,
        "GET /search?q=Maringa&uf=PR&ddd=44&cidade=maringa&limit=3 HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n",
    );
    assert_eq!(st, 200);
    assert_eq!(serde_json::from_str::<serde_json::Value>(&body).unwrap().as_array().unwrap().len(), 3);
    let (st, _) = http_req(addr, "GET /search HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n");
    assert_eq!(st, 400);

    // /openapi.json and /swagger.json
    for route in ["/openapi.json", "/swagger.json"] {
        let (st, body) = http_req(
            addr,
            &format!("GET {route} HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n"),
        );
        assert_eq!(st, 200);
        let schema: serde_json::Value = serde_json::from_str(&body).unwrap();
        assert!(schema["paths"].as_object().unwrap().contains_key("/search"));
    }

    // 404, 405, 413, 431, invalid UTF-8 header
    let (st, _) = http_req(addr, "GET /nope HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n");
    assert_eq!(st, 404);
    let (st, _) = http_req(addr, "DELETE /cep/01001001 HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n");
    assert_eq!(st, 405);
    let (st, _) = http_req(
        addr,
        "POST /cep HTTP/1.1\r\nHost: x\r\nContent-Length: 2000000\r\nConnection: close\r\n\r\n",
    );
    assert_eq!(st, 413);
    let big_hdr = format!("GET /health HTTP/1.1\r\nX: {}\r\n\r\n", "a".repeat(9000));
    let (st, _) = http_req(addr, &big_hdr);
    assert_eq!(st, 431);
    let (st, _, _) = http_req_bytes(addr, b"GET /\xff HTTP/1.1\r\nHost: x\r\n\r\n");
    assert_eq!(st, 400);

    shutdown.store(true, Ordering::Relaxed);
    handle.join().expect("graceful shutdown");
}

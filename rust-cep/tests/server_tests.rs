#![cfg(feature = "http")]

use cep::server::{compute_stats_json, parse_batch_input, serve_with_config, ServerConfig};
use cep::{load_cities, resolve_host_port, run_cli, DB_UPDATED_AT, VERSION};
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::thread;

fn s(vals: &[&str]) -> Vec<String> {
    vals.iter().map(|v| (*v).to_owned()).collect()
}

fn http_req_full(addr: std::net::SocketAddr, raw: &str) -> (u16, String, String) {
    let mut stream = TcpStream::connect(addr).expect("connect");
    stream.write_all(raw.as_bytes()).expect("write");
    stream.flush().expect("flush");
    let mut resp = Vec::new();
    stream.read_to_end(&mut resp).expect("read");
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

fn http_req(addr: std::net::SocketAddr, raw: &str) -> (u16, String) {
    let (st, _, body) = http_req_full(addr, raw);
    (st, body)
}

#[test]
fn host_port_parsing() {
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
    assert!(resolve_host_port(&s(&["--host"])).is_err());
    assert!(resolve_host_port(&s(&["--port"])).is_err());
    assert!(resolve_host_port(&s(&["--bogus"])).is_err());

    let mut out = Vec::new();
    let mut err = Vec::new();
    assert_eq!(run_cli("cep", &s(&["--serve", "--bogus"]), &mut out, &mut err), 1);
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
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
    let addr = listener.local_addr().expect("addr");
    let cfg = ServerConfig {
        cors: true,
        workers: 2,
        timeout_secs: 5,
    };
    thread::spawn(move || serve_with_config(listener, cfg));

    // Root JSON + ETag + 304 + CORS
    let (st, head, body) =
        http_req_full(addr, "GET / HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n");
    assert_eq!(st, 200);
    assert!(head.contains("Access-Control-Allow-Origin: *"));
    assert!(head.contains("Cache-Control: public, max-age=3600"));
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

    // OPTIONS preflight
    let (st, head, _) = http_req_full(
        addr,
        "OPTIONS /cep/01001001 HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n",
    );
    assert_eq!(st, 204);
    assert!(head.contains("Access-Control-Allow-Origin: *"));

    // Root HTML
    let (st, body) = http_req(
        addr,
        "GET / HTTP/1.1\r\nHost: x\r\nAccept: text/html,application/xhtml+xml\r\nConnection: close\r\n\r\n",
    );
    assert_eq!(st, 200);
    assert!(body.starts_with("<!doctype html>"));
    assert!(body.contains("/openapi.json"));

    // /health
    let (st, body) = http_req(addr, "GET /health HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n");
    assert_eq!(st, 200);
    assert_eq!(body, "{\"status\":\"ok\"}");

    // /cep/{cep}
    let (st, body) = http_req(addr, "GET /cep/01001001 HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n");
    assert_eq!(st, 200);
    assert!(body.contains("\"Praça da Sé\""));

    let (st, body) = http_req(addr, "GET /cep/99999999 HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n");
    assert_eq!(st, 404);
    assert!(body.contains("\"municipio\":null"));

    let (st, body) = http_req(addr, "GET /cep/123 HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n");
    assert_eq!(st, 400);
    assert!(body.contains("\"municipio\":null"));

    // /cep?prefix=...
    let (st, body) = http_req(
        addr,
        "GET /cep?prefix=01001&limit=3 HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n",
    );
    assert_eq!(st, 200);
    let arr: serde_json::Value = serde_json::from_str(&body).unwrap();
    assert_eq!(arr.as_array().unwrap().len(), 3);

    // /exists/{cep}
    let (st, body) = http_req(addr, "GET /exists/01001001 HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n");
    assert_eq!(st, 200);
    assert_eq!(body, "{\"cep\":\"01001001\",\"exists\":true}");

    // Batch lookup & exists
    let (st, body) = http_req(
        addr,
        "GET /cep?ceps=01001001,99999999,123 HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n",
    );
    assert_eq!(st, 200);
    let arr: serde_json::Value = serde_json::from_str(&body).unwrap();
    assert_eq!(arr.as_array().unwrap().len(), 3);

    // /stats
    let (st, body) = http_req(addr, "GET /stats HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n");
    assert_eq!(st, 200);
    let st_json: serde_json::Value = serde_json::from_str(&body).unwrap();
    assert_eq!(st_json["totalCeps"], 1_623_192);

    // /cidades + filters + /cidades/{ibge}
    let (st, body) = http_req(
        addr,
        "GET /cidades?uf=PR&ddd=44&q=maringa HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n",
    );
    assert_eq!(st, 200);
    let cid_arr: serde_json::Value = serde_json::from_str(&body).unwrap();
    assert_eq!(cid_arr.as_array().unwrap().len(), 1);
    assert_eq!(cid_arr[0]["ibge"], 4_115_200);

    let (st, body) = http_req(addr, "GET /cidades/3550308 HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n");
    assert_eq!(st, 200);
    let sp: serde_json::Value = serde_json::from_str(&body).unwrap();
    assert_eq!(sp["municipio"], "São Paulo");

    let (st, _) = http_req(addr, "GET /cidades/9999999 HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n");
    assert_eq!(st, 404);

    // /metrics
    let (st, body) = http_req(addr, "GET /metrics HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n");
    assert_eq!(st, 200);
    assert!(body.contains("cep_http_requests_total"));
    assert!(body.contains("cep_http_hits_total"));

    // /search with filters
    let (st, body) = http_req(
        addr,
        "GET /search?q=Maringa&uf=PR&ddd=44&cidade=maringa&limit=3 HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n",
    );
    assert_eq!(st, 200);
    let s_arr: serde_json::Value = serde_json::from_str(&body).unwrap();
    let s_items = s_arr.as_array().unwrap();
    assert_eq!(s_items.len(), 3);
    assert!(s_items.iter().all(|i| i["municipio"] == "Maringá" && i["uf"] == "PR"));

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
        assert_eq!(schema["openapi"], "3.0.3");
        assert!(schema["paths"].as_object().unwrap().contains_key("/metrics"));
        assert!(schema["paths"].as_object().unwrap().contains_key("/search"));
    }

    // 404 and 405
    let (st, _) = http_req(addr, "GET /nope HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n");
    assert_eq!(st, 404);
    let (st, _) = http_req(addr, "DELETE /cep/01001001 HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n");
    assert_eq!(st, 405);
}

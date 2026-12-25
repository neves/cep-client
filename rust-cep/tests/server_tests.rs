use cep::server::{compute_stats_json, parse_batch_input, serve};
use cep::{load_cities, resolve_host_port, run_cli, DB_UPDATED_AT, VERSION};
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::thread;

fn s(vals: &[&str]) -> Vec<String> {
    vals.iter().map(|v| (*v).to_owned()).collect()
}

fn http_req(addr: std::net::SocketAddr, raw: &str) -> (u16, String) {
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
    (status, body.to_owned())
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

    // Invalid flag via run_cli --serve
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
fn live_server_routes_and_batch() {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
    let addr = listener.local_addr().expect("addr");
    thread::spawn(move || serve(listener));

    let (st, body) = http_req(addr, "GET / HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n");
    assert_eq!(st, 200);
    let root: serde_json::Value = serde_json::from_str(&body).unwrap();
    assert_eq!(root["name"], "cep");
    assert_eq!(root["version"], VERSION);

    let (st, body) = http_req(
        addr,
        "GET / HTTP/1.1\r\nHost: x\r\nAccept: text/html,application/xhtml+xml\r\nConnection: close\r\n\r\n",
    );
    assert_eq!(st, 200);
    assert!(body.starts_with("<!doctype html>"));
    assert!(body.contains("/openapi.json"));

    let (st, body) = http_req(addr, "GET /health HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n");
    assert_eq!(st, 200);
    assert_eq!(body, "{\"status\":\"ok\"}");

    let (st, body) = http_req(addr, "GET /cep/01001001 HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n");
    assert_eq!(st, 200);
    assert!(body.contains("\"Praça da Sé\""));

    let (st, body) = http_req(addr, "GET /cep/99999999 HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n");
    assert_eq!(st, 404);
    assert!(body.contains("\"municipio\":null"));

    let (st, body) = http_req(addr, "GET /cep/123 HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n");
    assert_eq!(st, 400);
    assert!(body.contains("\"municipio\":null"));

    let (st, body) = http_req(addr, "HEAD /cep/01001001 HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n");
    assert_eq!(st, 200);
    assert!(body.is_empty());

    let (st, body) = http_req(addr, "GET /exists/01001001 HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n");
    assert_eq!(st, 200);
    assert_eq!(body, "{\"cep\":\"01001001\",\"exists\":true}");

    let (st, body) = http_req(addr, "GET /exists/99999999 HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n");
    assert_eq!(st, 404);
    assert_eq!(body, "{\"cep\":\"99999999\",\"exists\":false}");

    let (st, body) = http_req(addr, "GET /exists/123 HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n");
    assert_eq!(st, 400);
    assert_eq!(body, "{\"cep\":\"123\",\"exists\":false}");

    // GET batch lookup
    let (st, body) = http_req(
        addr,
        "GET /cep?ceps=01001001,99999999,123 HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n",
    );
    assert_eq!(st, 200);
    let arr: serde_json::Value = serde_json::from_str(&body).unwrap();
    assert_eq!(arr.as_array().unwrap().len(), 3);
    assert_eq!(arr[0]["uf"], "SP");
    assert!(arr[1]["municipio"].is_null());
    assert!(arr[2]["municipio"].is_null());

    // POST batch lookup with JSON array
    let post_body = "[\"01001001\",\"86130387\"]";
    let (st, body) = http_req(
        addr,
        &format!(
            "POST /cep HTTP/1.1\r\nHost: x\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{post_body}",
            post_body.len()
        ),
    );
    assert_eq!(st, 200);
    let arr: serde_json::Value = serde_json::from_str(&body).unwrap();
    assert_eq!(arr.as_array().unwrap().len(), 2);
    assert_eq!(arr[1]["uf"], "PR");

    // GET & POST batch exists
    let (st, body) = http_req(
        addr,
        "GET /exists?ceps=01001001,99999999 HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n",
    );
    assert_eq!(st, 200);
    let arr: serde_json::Value = serde_json::from_str(&body).unwrap();
    assert_eq!(arr[0]["exists"], true);
    assert_eq!(arr[1]["exists"], false);

    let ex_body = "01001001\n123";
    let (st, body) = http_req(
        addr,
        &format!(
            "POST /exists HTTP/1.1\r\nHost: x\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{ex_body}",
            ex_body.len()
        ),
    );
    assert_eq!(st, 200);
    let arr: serde_json::Value = serde_json::from_str(&body).unwrap();
    assert_eq!(arr[0]["exists"], true);
    assert_eq!(arr[1]["exists"], false);

    // Empty batch returns 400
    let (st, _) = http_req(addr, "GET /cep HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n");
    assert_eq!(st, 400);
    let (st, _) = http_req(addr, "GET /exists HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n");
    assert_eq!(st, 400);

    // /stats
    let (st, body) = http_req(addr, "GET /stats HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n");
    assert_eq!(st, 200);
    let st_json: serde_json::Value = serde_json::from_str(&body).unwrap();
    assert_eq!(st_json["totalCeps"], 1_623_192);
    assert_eq!(st_json["version"], VERSION);

    // /cidades
    let (st, body) = http_req(addr, "GET /cidades HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n");
    assert_eq!(st, 200);
    let cid_json: serde_json::Value = serde_json::from_str(&body).unwrap();
    let arr = cid_json.as_array().unwrap();
    assert_eq!(arr.len(), 5_571);
    let sp = arr.iter().find(|c| c["ibge"] == 3_550_308).unwrap();
    assert_eq!(sp["cepPrefixo"], "01001");
    assert_eq!(sp["ddd"], 11);
    assert!(sp["codigo"].as_u64().unwrap() >= 1);
    assert!(sp["ceps"].as_u64().unwrap() > 0);

    // /openapi.json and /swagger.json
    for route in ["/openapi.json", "/swagger.json"] {
        let (st, body) = http_req(
            addr,
            &format!("GET {route} HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n"),
        );
        assert_eq!(st, 200);
        let schema: serde_json::Value = serde_json::from_str(&body).unwrap();
        assert_eq!(schema["openapi"], "3.0.3");
        assert_eq!(schema["info"]["version"], VERSION);
        let paths = schema["paths"].as_object().unwrap();
        for p in ["/health", "/stats", "/cidades", "/cep/{cep}", "/cep", "/exists/{cep}", "/exists"] {
            assert!(paths.contains_key(p), "missing path {p} in {route}");
        }
    }

    // 404 and 405
    let (st, _) = http_req(addr, "GET /nope HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n");
    assert_eq!(st, 404);
    let (st, _) = http_req(addr, "DELETE /cep/01001001 HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n");
    assert_eq!(st, 405);
}

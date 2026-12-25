mod assets;
mod routes;

use std::io::Write;
use std::net::TcpListener;

use cep_core::{format_lookup_json, load_cities, City};

pub use cep_core::{compute_cidades_json, compute_stats_json};
pub use routes::parse_batch_input;

pub struct ServerState {
    dict: Vec<u8>,
    cities: Vec<City>,
    bucket_cache: Option<(usize, Vec<u8>)>,
    stats_json: Option<String>,
    cidades_json: Option<String>,
    pub(crate) root_json: String,
    pub(crate) root_html: String,
    pub(crate) openapi_json: String,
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
            root_json: assets::build_root_json(),
            root_html: assets::build_root_html(),
            openapi_json: assets::build_openapi_json(),
        }
    }

    pub fn format_lookup(&mut self, cep: usize, digits: &str) -> String {
        format_lookup_json(&self.dict, &self.cities, &mut self.bucket_cache, cep, digits)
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

pub fn serve(listener: TcpListener) {
    let mut state = ServerState::new();
    for incoming in listener.incoming() {
        if let Ok(stream) = incoming {
            routes::handle_client(stream, &mut state);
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

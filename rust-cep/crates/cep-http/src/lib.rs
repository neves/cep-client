mod assets;
mod routes;

use std::io::Write;
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{mpsc, Arc, Mutex, OnceLock};
use std::thread;
use std::time::Duration;

use cep_core::{
    format_cidades_filtered, format_stats_json, load_cities, scan_city_stats, City, CityFilter,
    CityScan,
};

pub use cep_core::{compute_cidades_json, compute_stats_json};
pub use routes::parse_batch_input;

#[derive(Clone, Copy, Debug)]
pub struct ServerConfig {
    pub cors: bool,
    pub workers: usize,
    pub timeout_secs: u64,
}

impl Default for ServerConfig {
    fn default() -> Self {
        Self {
            cors: false,
            workers: 4,
            timeout_secs: 5,
        }
    }
}

pub(crate) struct StatsBundle {
    pub scan: CityScan,
    pub stats_json: String,
    pub stats_etag: String,
    pub cidades_json: String,
    pub cidades_etag: String,
}

#[derive(Default)]
pub(crate) struct Metrics {
    pub requests: AtomicU64,
    pub hits: AtomicU64,
    pub misses: AtomicU64,
    pub errors: AtomicU64,
    pub duration_us: AtomicU64,
}

impl Metrics {
    pub fn format_prometheus(&self) -> String {
        let reqs = self.requests.load(Ordering::Relaxed);
        let hits = self.hits.load(Ordering::Relaxed);
        let misses = self.misses.load(Ordering::Relaxed);
        let errors = self.errors.load(Ordering::Relaxed);
        let dur_s = self.duration_us.load(Ordering::Relaxed) as f64 / 1_000_000.0;
        format!(
            "# TYPE cep_http_requests_total counter\n\
             cep_http_requests_total {reqs}\n\
             # TYPE cep_http_hits_total counter\n\
             cep_http_hits_total {hits}\n\
             # TYPE cep_http_misses_total counter\n\
             cep_http_misses_total {misses}\n\
             # TYPE cep_http_errors_total counter\n\
             cep_http_errors_total {errors}\n\
             # TYPE cep_http_request_duration_seconds_sum counter\n\
             cep_http_request_duration_seconds_sum {dur_s:.6}\n\
             # TYPE cep_http_request_duration_seconds_count counter\n\
             cep_http_request_duration_seconds_count {reqs}\n"
        )
    }
}

pub(crate) fn fnv1a_etag(bytes: &[u8]) -> String {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for &b in bytes {
        h ^= b as u64;
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    format!("\"{h:016x}\"")
}

pub(crate) struct SharedState {
    pub dict: Vec<u8>,
    pub cities: Vec<City>,
    pub root_json: String,
    pub root_etag: String,
    pub root_html: String,
    pub root_html_etag: String,
    pub openapi_json: String,
    pub openapi_etag: String,
    pub cors: bool,
    pub timeout: Duration,
    pub metrics: Metrics,
    stats_bundle: OnceLock<StatsBundle>,
}

impl SharedState {
    pub fn new(cfg: ServerConfig) -> Self {
        let (dict, cities) = load_cities();
        let root_json = assets::build_root_json();
        let root_etag = fnv1a_etag(root_json.as_bytes());
        let root_html = assets::build_root_html();
        let root_html_etag = fnv1a_etag(root_html.as_bytes());
        let openapi_json = assets::build_openapi_json();
        let openapi_etag = fnv1a_etag(openapi_json.as_bytes());
        Self {
            dict,
            cities,
            root_json,
            root_etag,
            root_html,
            root_html_etag,
            openapi_json,
            openapi_etag,
            cors: cfg.cors,
            timeout: Duration::from_secs(cfg.timeout_secs.max(1)),
            metrics: Metrics::default(),
            stats_bundle: OnceLock::new(),
        }
    }

    pub fn stats_bundle(&self) -> &StatsBundle {
        self.stats_bundle.get_or_init(|| {
            let scan = scan_city_stats(self.cities.len());
            let stats_json = format_stats_json(&self.dict, &self.cities, &scan);
            let stats_etag = fnv1a_etag(stats_json.as_bytes());
            let cidades_json =
                format_cidades_filtered(&self.dict, &self.cities, &scan, &CityFilter::default());
            let cidades_etag = fnv1a_etag(cidades_json.as_bytes());
            StatsBundle {
                scan,
                stats_json,
                stats_etag,
                cidades_json,
                cidades_etag,
            }
        })
    }
}

pub fn serve_with_config(listener: TcpListener, cfg: ServerConfig) {
    let shutdown = Arc::new(AtomicBool::new(false));
    serve_until(listener, cfg, shutdown);
}

pub fn serve_until(listener: TcpListener, cfg: ServerConfig, shutdown: Arc<AtomicBool>) {
    let state = Arc::new(SharedState::new(cfg));
    let workers = cfg.workers.max(1);
    let (tx, rx) = mpsc::sync_channel::<TcpStream>(workers * 16);
    let rx = Arc::new(Mutex::new(rx));

    let mut handles = Vec::with_capacity(workers);
    for _ in 0..workers {
        let rx = Arc::clone(&rx);
        let state = Arc::clone(&state);
        handles.push(thread::spawn(move || {
            let mut bucket_cache: Option<(usize, Vec<u8>)> = None;
            loop {
                let stream = {
                    let guard = rx.lock().unwrap();
                    guard.recv()
                };
                match stream {
                    Ok(s) => routes::handle_client(s, &state, &mut bucket_cache),
                    Err(_) => break,
                }
            }
        }));
    }

    let _ = listener.set_nonblocking(true);
    while !shutdown.load(Ordering::Relaxed) {
        match listener.accept() {
            Ok((stream, _)) => {
                let _ = stream.set_nonblocking(false);
                if tx.send(stream).is_err() {
                    break;
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                thread::sleep(Duration::from_millis(20));
            }
            Err(_) => break,
        }
    }

    drop(tx);
    for h in handles {
        let _ = h.join();
    }
}

pub fn run_server_with_config(
    host: &str,
    port: &str,
    cfg: ServerConfig,
    stderr: &mut impl Write,
) -> i32 {
    let addr = format!("{host}:{port}");
    let listener = match TcpListener::bind(&addr) {
        Ok(l) => l,
        Err(e) => {
            let _ = writeln!(stderr, "Erro ao iniciar em {addr}: {e}");
            return 1;
        }
    };
    let _ = writeln!(
        stderr,
        "cep escutando em http://{addr} (workers={}, cors={})",
        cfg.workers.max(1),
        cfg.cors
    );
    serve_with_config(listener, cfg);
    0
}

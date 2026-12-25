pub mod bitmap;
pub mod codec;
pub mod data;
pub mod format;
pub mod lookup;
pub mod stats;

pub use bitmap::cep_exists;
pub use codec::{parse_cep, read_text, text, u32at, u64at, varint, Text};
pub use data::{BITMAP, CITIES, DB_UPDATED_AT, NAMES, NAMES_INDEX, ROWS, ROW_INDEX, VERSION};
pub use format::{format_lookup_json, format_null, quote};
pub use lookup::{load_cities, lookup_name, lookup_row, City};
pub use stats::{compute_cidades_json, compute_stats_json};

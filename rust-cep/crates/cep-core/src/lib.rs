pub mod bitmap;
pub mod codec;
pub mod data;
pub mod format;
pub mod lookup;
#[cfg(feature = "search")]
pub mod search;
pub mod stats;

pub use bitmap::cep_exists;
pub use codec::{parse_cep, read_text, text, u32at, u64at, varint, Text};
pub use data::{BITMAP, CITIES, DB_UPDATED_AT, NAMES, NAMES_INDEX, ROWS, ROW_INDEX, VERSION};
pub use format::{
    csv_field, format_lookup_json, format_lookup_with, format_null, format_null_with,
    format_row_fields, quote, OutputFormat,
};
pub use lookup::{load_cities, lookup_name, lookup_prefix, lookup_row, parse_cep_prefix, City};
#[cfg(feature = "search")]
pub use search::search_ceps;
pub use stats::{
    compute_cidades_json, compute_stats_json, find_cidade_by_ibge, fold_ascii,
    format_cidades_filtered, format_stats_json, scan_city_stats, CityFilter, CityScan,
};

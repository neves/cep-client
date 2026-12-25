pub static BITMAP: &[u8] = include_bytes!("../../../data/bitmap.bin");
pub static CITIES: &[u8] = include_bytes!("../../../data/cities.zst");
pub static NAMES: &[u8] = include_bytes!("../../../data/names.zst");
pub static NAMES_INDEX: &[u8] = include_bytes!("../../../data/names.idx");
pub static ROWS: &[u8] = include_bytes!("../../../data/rows.zst");
pub static ROW_INDEX: &[u8] = include_bytes!("../../../data/rows.idx");

pub const VERSION: &str = env!("CARGO_PKG_VERSION");
pub const DB_UPDATED_AT: &str = env!("DB_UPDATED_AT");

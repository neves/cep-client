use std::collections::HashSet;

use crate::codec::{text, u32at, varint};
use crate::data::{NAMES, NAMES_INDEX, ROWS, ROW_INDEX};
use crate::format::{format_row_fields, OutputFormat};
use crate::lookup::City;
use crate::stats::fold_ascii;

fn find_matching_name_ids(query_folded: &str, hood: bool) -> HashSet<usize> {
    let street_count = u32at(NAMES_INDEX, 0);
    let hood_count = u32at(NAMES_INDEX, 4);
    let street_chunks = u32at(NAMES_INDEX, 8);
    let hood_chunks = u32at(NAMES_INDEX, 12);
    let (total, chunks, base) = if hood {
        (hood_count, hood_chunks, 16 + (street_chunks + 1) * 4)
    } else {
        (street_count, street_chunks, 16)
    };

    let mut matched = HashSet::new();
    let mut id = 1usize;
    for ch in 0..chunks {
        let start = u32at(NAMES_INDEX, base + ch * 4);
        let end = u32at(NAMES_INDEX, base + (ch + 1) * 4);
        let raw = zstd::stream::decode_all(&NAMES[start..end]).unwrap();
        let mut p = 0;
        let n = varint(&raw, &mut p);
        let mut prev = Vec::new();
        for _ in 0..n {
            if id > total {
                break;
            }
            let common = varint(&raw, &mut p);
            let len = varint(&raw, &mut p);
            prev.truncate(common);
            prev.extend_from_slice(&raw[p..p + len]);
            p += len;
            if let Ok(s) = std::str::from_utf8(&prev) {
                if fold_ascii(s).contains(query_folded) {
                    matched.insert(id);
                }
            }
            id += 1;
        }
    }
    matched
}

/// Stream-scan streets, neighborhoods, and city names without any extra embedded index file.
pub fn search_ceps(
    query: &str,
    dict: &[u8],
    cities: &[City],
    limit: usize,
    fmt: OutputFormat,
) -> Vec<String> {
    let q_folded = fold_ascii(query.trim());
    if q_folded.is_empty() || limit == 0 {
        return Vec::new();
    }

    let street_ids = find_matching_name_ids(&q_folded, false);
    let hood_ids = find_matching_name_ids(&q_folded, true);
    let mut city_ids = HashSet::new();
    for (i, c) in cities.iter().enumerate() {
        if fold_ascii(text(dict, c.municipio)).contains(&q_folded) {
            city_ids.insert(i + 1);
        }
    }

    if street_ids.is_empty() && hood_ids.is_empty() && city_ids.is_empty() {
        return Vec::new();
    }

    let mut out = Vec::new();
    let buckets = (ROW_INDEX.len() / 4) - 1;
    for b in 0..buckets {
        let start = u32at(ROW_INDEX, b * 4);
        let end = u32at(ROW_INDEX, (b + 1) * 4);
        if start == end {
            continue;
        }
        let rows = zstd::stream::decode_all(&ROWS[start..end]).unwrap();
        let mut q = 0;
        let mut number = b * 100000;
        let runs = varint(&rows, &mut q);
        for _ in 0..runs {
            let city_id = varint(&rows, &mut q);
            let cnt = varint(&rows, &mut q);
            let city_hit = city_ids.contains(&city_id);
            for _ in 0..cnt {
                number += varint(&rows, &mut q);
                let street_id = varint(&rows, &mut q);
                let hood_id = varint(&rows, &mut q);
                if city_hit || street_ids.contains(&street_id) || hood_ids.contains(&hood_id) {
                    let digits = format!("{number:08}");
                    out.push(format_row_fields(
                        dict, cities, &digits, city_id, street_id, hood_id, fmt,
                    ));
                    if out.len() >= limit {
                        return out;
                    }
                }
            }
        }
    }
    out
}

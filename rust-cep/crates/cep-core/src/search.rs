use std::collections::HashSet;

use crate::codec::{text, u32at, varint};
use crate::data::{NAMES, NAMES_INDEX, ROWS, ROW_INDEX};
use crate::format::{format_row_fields, OutputFormat};
use crate::lookup::City;
use crate::stats::fold_ascii;

#[derive(Debug, Default, Clone, Copy)]
pub struct SearchFilter<'a> {
    pub query: Option<&'a str>,
    pub uf: Option<&'a str>,
    pub ddd: Option<u8>,
    pub cidade: Option<&'a str>,
    pub ibge: Option<u32>,
}

impl SearchFilter<'_> {
    pub fn has_city_filter(&self) -> bool {
        self.uf.is_some() || self.ddd.is_some() || self.cidade.is_some() || self.ibge.is_some()
    }
}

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

/// Stream-scan streets, neighborhoods, and city names with optional UF/DDD/city/IBGE filters.
pub fn search_ceps(
    filter: &SearchFilter<'_>,
    dict: &[u8],
    cities: &[City],
    limit: usize,
    fmt: OutputFormat,
) -> Vec<String> {
    if limit == 0 {
        return Vec::new();
    }

    let q_folded = filter
        .query
        .map(|q| fold_ascii(q.trim()))
        .filter(|q| !q.is_empty());
    let has_city_filter = filter.has_city_filter();

    if q_folded.is_none() && !has_city_filter {
        return Vec::new();
    }

    let uf_upper = filter.uf.map(|u| u.to_ascii_uppercase());
    let cidade_folded = filter.cidade.map(|c| fold_ascii(c.trim()));

    let allowed_cities: Option<HashSet<usize>> = if has_city_filter {
        let mut set = HashSet::new();
        for (i, c) in cities.iter().enumerate() {
            if let Some(ibge) = filter.ibge {
                if c.ibge != ibge {
                    continue;
                }
            }
            if let Some(ddd) = filter.ddd {
                if c.ddd != ddd {
                    continue;
                }
            }
            if let Some(ref uf) = uf_upper {
                if !text(dict, c.uf).eq_ignore_ascii_case(uf) {
                    continue;
                }
            }
            if let Some(ref cid) = cidade_folded {
                if !fold_ascii(text(dict, c.municipio)).contains(cid.as_str()) {
                    continue;
                }
            }
            set.insert(i + 1);
        }
        if set.is_empty() {
            return Vec::new();
        }
        Some(set)
    } else {
        None
    };

    let (street_ids, hood_ids, query_city_ids) = if let Some(ref qf) = q_folded {
        let s_ids = find_matching_name_ids(qf, false);
        let h_ids = find_matching_name_ids(qf, true);
        let mut c_ids = HashSet::new();
        for (i, c) in cities.iter().enumerate() {
            let id = i + 1;
            if let Some(ref allowed) = allowed_cities {
                if !allowed.contains(&id) {
                    continue;
                }
            }
            if fold_ascii(text(dict, c.municipio)).contains(qf.as_str()) {
                c_ids.insert(id);
            }
        }
        if s_ids.is_empty() && h_ids.is_empty() && c_ids.is_empty() {
            return Vec::new();
        }
        (s_ids, h_ids, c_ids)
    } else {
        (HashSet::new(), HashSet::new(), HashSet::new())
    };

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
            if let Some(ref allowed) = allowed_cities {
                if !allowed.contains(&city_id) {
                    for _ in 0..cnt {
                        number += varint(&rows, &mut q);
                        let _ = varint(&rows, &mut q);
                        let _ = varint(&rows, &mut q);
                    }
                    continue;
                }
            }
            let match_all_in_city = q_folded.is_none() || query_city_ids.contains(&city_id);
            for _ in 0..cnt {
                number += varint(&rows, &mut q);
                let street_id = varint(&rows, &mut q);
                let hood_id = varint(&rows, &mut q);
                if match_all_in_city
                    || street_ids.contains(&street_id)
                    || hood_ids.contains(&hood_id)
                {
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

use std::collections::BTreeMap;

use crate::codec::{text, u32at, varint};
use crate::data::{DB_UPDATED_AT, NAMES_INDEX, ROWS, ROW_INDEX, VERSION};
use crate::format::quote;
use crate::lookup::City;

#[derive(Debug, Clone)]
pub struct CityScan {
    pub counts: Vec<usize>,
    pub min_cep: Vec<Option<usize>>,
    pub total_ceps: usize,
}

#[derive(Debug, Default, Clone, Copy)]
pub struct CityFilter<'a> {
    pub uf: Option<&'a str>,
    pub ddd: Option<u8>,
    pub query: Option<&'a str>,
    pub ibge: Option<u32>,
}

impl CityFilter<'_> {
    pub fn is_empty(&self) -> bool {
        self.uf.is_none() && self.ddd.is_none() && self.query.is_none() && self.ibge.is_none()
    }
}

/// Shared predicate used by both `cidades` filtering and `search` city filtering.
pub fn city_matches(
    dict: &[u8],
    c: &City,
    ibge: Option<u32>,
    ddd: Option<u8>,
    uf_upper: Option<&str>,
    query_folded: Option<&str>,
) -> bool {
    if ibge.is_some_and(|code| c.ibge != code) {
        return false;
    }
    if ddd.is_some_and(|d| c.ddd != d) {
        return false;
    }
    if uf_upper.is_some_and(|uf| !text(dict, c.uf).eq_ignore_ascii_case(uf)) {
        return false;
    }
    if query_folded.is_some_and(|q| !fold_ascii(text(dict, c.municipio)).contains(q)) {
        return false;
    }
    true
}

/// Single-pass scan over all compressed row buckets, shared by `/stats` and `/cidades`.
pub fn scan_city_stats(city_count: usize) -> CityScan {
    let mut counts = vec![0usize; city_count];
    let mut min_cep: Vec<Option<usize>> = vec![None; city_count];
    let mut total_ceps = 0usize;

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
            counts[city_id - 1] += cnt;
            total_ceps += cnt;
            for _ in 0..cnt {
                number += varint(&rows, &mut q);
                let _ = varint(&rows, &mut q);
                let _ = varint(&rows, &mut q);
                if min_cep[city_id - 1].is_none() {
                    min_cep[city_id - 1] = Some(number);
                }
            }
        }
    }

    CityScan {
        counts,
        min_cep,
        total_ceps,
    }
}

/// Fold common Portuguese diacritics to lowercase ASCII for forgiving substring matching.
pub fn fold_ascii(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        let mapped = match c {
            'Á' | 'À' | 'Â' | 'Ã' | 'Ä' | 'á' | 'à' | 'â' | 'ã' | 'ä' => 'a',
            'É' | 'È' | 'Ê' | 'Ë' | 'é' | 'è' | 'ê' | 'ë' => 'e',
            'Í' | 'Ì' | 'Î' | 'Ï' | 'í' | 'ì' | 'î' | 'ï' => 'i',
            'Ó' | 'Ò' | 'Ô' | 'Õ' | 'Ö' | 'ó' | 'ò' | 'ô' | 'õ' | 'ö' => 'o',
            'Ú' | 'Ù' | 'Û' | 'Ü' | 'ú' | 'ù' | 'û' | 'ü' => 'u',
            'Ç' | 'ç' => 'c',
            'Ñ' | 'ñ' => 'n',
            other => other.to_ascii_lowercase(),
        };
        out.push(mapped);
    }
    out
}

fn format_cidade_item(dict: &[u8], i: usize, c: &City, scan: &CityScan) -> String {
    let prefix = scan.min_cep[i]
        .map(|n| format!("{:05}", n / 1000))
        .unwrap_or_default();
    format!(
        "{{\"codigo\":{},\"ibge\":{},\"municipio\":{},\"uf\":{},\"cepPrefixo\":{},\"ceps\":{},\"ddd\":{}}}",
        i + 1,
        c.ibge,
        quote(text(dict, c.municipio)),
        quote(text(dict, c.uf)),
        quote(&prefix),
        scan.counts[i],
        c.ddd
    )
}

pub fn format_cidades_filtered(
    dict: &[u8],
    cities: &[City],
    scan: &CityScan,
    filter: &CityFilter<'_>,
) -> String {
    let uf_upper = filter.uf.map(|u| u.to_ascii_uppercase());
    let q_folded = filter.query.map(fold_ascii);

    let mut out = String::with_capacity(if filter.is_empty() { 512 * 1024 } else { 4096 });
    out.push('[');
    let mut first = true;
    for (i, c) in cities.iter().enumerate() {
        if !city_matches(
            dict,
            c,
            filter.ibge,
            filter.ddd,
            uf_upper.as_deref(),
            q_folded.as_deref(),
        ) {
            continue;
        }
        if !first {
            out.push(',');
        }
        first = false;
        out.push_str(&format_cidade_item(dict, i, c, scan));
    }
    out.push(']');
    out
}

pub fn find_cidade_by_ibge(
    dict: &[u8],
    cities: &[City],
    scan: &CityScan,
    ibge: u32,
) -> Option<String> {
    cities
        .iter()
        .enumerate()
        .find(|(_, c)| c.ibge == ibge)
        .map(|(i, c)| format_cidade_item(dict, i, c, scan))
}

pub fn format_stats_json(dict: &[u8], cities: &[City], scan: &CityScan) -> String {
    let mut state_counts: BTreeMap<&str, usize> = BTreeMap::new();
    for (city, &cnt) in cities.iter().zip(scan.counts.iter()) {
        *state_counts.entry(text(dict, city.uf)).or_insert(0) += cnt;
    }

    let street_count = u32at(NAMES_INDEX, 0);
    let hood_count = u32at(NAMES_INDEX, 4);

    let mut out = String::with_capacity(512 * 1024);
    out.push_str("{\"version\":");
    out.push_str(&quote(VERSION));
    out.push_str(",\"databaseUpdatedAt\":");
    out.push_str(&quote(DB_UPDATED_AT));
    out.push_str(&format!(
        ",\"totalCeps\":{},\"totalCities\":{},\"totalStates\":{},\"totalStreets\":{street_count},\"totalNeighborhoods\":{hood_count},\"cepsByState\":{{",
        scan.total_ceps,
        cities.len(),
        state_counts.len()
    ));

    for (i, (uf, cnt)) in state_counts.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        out.push_str(&quote(uf));
        out.push(':');
        out.push_str(&cnt.to_string());
    }
    out.push_str("},\"cepsByCity\":[");

    let mut order: Vec<usize> = (0..cities.len()).collect();
    order.sort_by(|&a, &b| scan.counts[b].cmp(&scan.counts[a]).then_with(|| a.cmp(&b)));
    for (i, idx) in order.into_iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        let c = &cities[idx];
        out.push_str(&format!(
            "{{\"codigoIbge\":{},\"municipio\":{},\"uf\":{},\"ddd\":{},\"ceps\":{}}}",
            c.ibge,
            quote(text(dict, c.municipio)),
            quote(text(dict, c.uf)),
            c.ddd,
            scan.counts[idx]
        ));
    }
    out.push_str("]}");
    out
}

pub fn compute_cidades_json(dict: &[u8], cities: &[City]) -> String {
    let scan = scan_city_stats(cities.len());
    format_cidades_filtered(dict, cities, &scan, &CityFilter::default())
}

pub fn compute_stats_json(dict: &[u8], cities: &[City]) -> String {
    let scan = scan_city_stats(cities.len());
    format_stats_json(dict, cities, &scan)
}

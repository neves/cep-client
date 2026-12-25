use std::collections::BTreeMap;

use crate::codec::{text, u32at, varint};
use crate::data::{DB_UPDATED_AT, NAMES_INDEX, ROWS, ROW_INDEX, VERSION};
use crate::format::quote;
use crate::lookup::City;

pub fn compute_cidades_json(dict: &[u8], cities: &[City]) -> String {
    let mut city_counts = vec![0usize; cities.len()];
    let mut city_min_cep: Vec<Option<usize>> = vec![None; cities.len()];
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
            city_counts[city_id - 1] += cnt;
            for _ in 0..cnt {
                number += varint(&rows, &mut q);
                let _ = varint(&rows, &mut q);
                let _ = varint(&rows, &mut q);
                if city_min_cep[city_id - 1].is_none() {
                    city_min_cep[city_id - 1] = Some(number);
                }
            }
        }
    }

    let mut out = String::with_capacity(512 * 1024);
    out.push('[');
    for (i, c) in cities.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        let prefix = city_min_cep[i]
            .map(|n| format!("{:05}", n / 1000))
            .unwrap_or_default();
        out.push_str(&format!(
            "{{\"codigo\":{},\"ibge\":{},\"municipio\":{},\"uf\":{},\"cepPrefixo\":{},\"ceps\":{},\"ddd\":{}}}",
            i + 1,
            c.ibge,
            quote(text(dict, c.municipio)),
            quote(text(dict, c.uf)),
            quote(&prefix),
            city_counts[i],
            c.ddd
        ));
    }
    out.push(']');
    out
}

pub fn compute_stats_json(dict: &[u8], cities: &[City]) -> String {
    let mut city_counts = vec![0usize; cities.len()];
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
        let runs = varint(&rows, &mut q);
        for _ in 0..runs {
            let city_id = varint(&rows, &mut q);
            let cnt = varint(&rows, &mut q);
            city_counts[city_id - 1] += cnt;
            total_ceps += cnt;
            for _ in 0..cnt {
                let _ = varint(&rows, &mut q);
                let _ = varint(&rows, &mut q);
                let _ = varint(&rows, &mut q);
            }
        }
    }

    let mut state_counts: BTreeMap<&str, usize> = BTreeMap::new();
    for (city, &cnt) in cities.iter().zip(city_counts.iter()) {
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
        ",\"totalCeps\":{total_ceps},\"totalCities\":{},\"totalStates\":{},\"totalStreets\":{street_count},\"totalNeighborhoods\":{hood_count},\"cepsByState\":{{",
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
    order.sort_by(|&a, &b| city_counts[b].cmp(&city_counts[a]).then_with(|| a.cmp(&b)));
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
            city_counts[idx]
        ));
    }
    out.push_str("]}");
    out
}

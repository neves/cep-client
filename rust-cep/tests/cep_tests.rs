use cep::{
    cep_exists, csv_field, format_null, format_null_with, load_cities, lookup_name, lookup_prefix,
    lookup_row, parse_cep, parse_cep_prefix, quote, run_cli, run_lookup, search_ceps, text, u32at,
    OutputFormat, SearchFilter, HELP_TEXT, NAMES_INDEX, VERSION,
};
use std::io::Write;
use std::process::{Command, Stdio};

/// Deterministic SplitMix64 PRNG for zero-dependency property-based tests.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    fn range(&mut self, upper: usize) -> usize {
        (self.next() as usize) % upper
    }
}

fn load_fixture() -> Vec<(String, String)> {
    let raw = include_str!("fixtures/one_per_city.tsv");
    raw.lines()
        .map(|line| {
            let (cep, expected) = line.split_once('\t').expect("fixture tab");
            (cep.to_owned(), expected.to_owned())
        })
        .collect()
}

fn cli(argv0: &str, args: &[&str]) -> (i32, String, String) {
    let owned: Vec<String> = args.iter().map(|s| (*s).to_owned()).collect();
    let mut out = Vec::new();
    let mut err = Vec::new();
    let code = run_cli(argv0, &owned, &mut out, &mut err);
    (
        code,
        String::from_utf8(out).unwrap(),
        String::from_utf8(err).unwrap(),
    )
}

#[test]
fn help_and_version_flags() {
    for flag in ["-h", "--help"] {
        let (rc, out, err) = cli("cep", &[flag]);
        assert_eq!(rc, 0);
        assert_eq!(out, HELP_TEXT);
        assert!(err.is_empty());
    }
    for flag in ["-v", "--version"] {
        let (rc, out, err) = cli("cep", &[flag]);
        assert_eq!(rc, 0);
        assert_eq!(out, format!("cep {VERSION}\n"));
        assert!(err.is_empty());
    }
}

#[test]
fn parse_and_quote_and_format_edges() {
    assert_eq!(parse_cep("01001001"), Some((1_001_001, *b"01001001")));
    assert_eq!(parse_cep("01001-001"), Some((1_001_001, *b"01001001")));
    assert_eq!(parse_cep("01001-00"), None);
    assert_eq!(parse_cep("010010019"), None);
    assert_eq!(parse_cep("0100100a"), None);
    assert_eq!(parse_cep(""), None);

    assert_eq!(
        quote("a\"b\\c\nd\re\tf\x07"),
        "\"a\\\"b\\\\c\\nd\\re\\tf\\u0007\""
    );
    assert_eq!(csv_field("a,b\"c"), "\"a,b\"\"c\"");
    assert_eq!(csv_field("plain"), "plain");

    assert_eq!(
        format_null("123"),
        "{\"cep\":\"123\",\"municipio\":null,\"uf\":null,\"codigoIbge\":null,\"ddd\":null,\"logradouro\":null,\"bairro\":null}"
    );
    assert!(format_null_with("123", OutputFormat::Pretty).contains("\n  \"cep\": \"123\""));
    assert_eq!(format_null_with("123", OutputFormat::Tsv), "123\t\t\t\t\t\t");
    assert_eq!(format_null_with("123", OutputFormat::Csv), "123,,,,,,");

    // Prefix edges
    assert_eq!(parse_cep_prefix("01001-"), Some((1_001_000, 1_001_999)));
    assert_eq!(parse_cep_prefix(""), None);
    assert_eq!(parse_cep_prefix("123456789"), None);
    assert_eq!(lookup_prefix("01001", 0), Some(Vec::new()));
    assert_eq!(lookup_prefix("000", 5), Some(Vec::new())); // empty bucket
    assert_eq!(lookup_prefix("01000", 5), Some(Vec::new())); // stops at number > hi
    assert_eq!(lookup_prefix("99999999", 5), Some(Vec::new())); // reaches end of buckets

    // run_lookup wrapper
    let mut out = Vec::new();
    let mut err = Vec::new();
    let rc = run_lookup(&["01001001".to_owned()], &mut out, &mut err);
    assert_eq!(rc, 0);
    assert!(err.is_empty());
    assert!(String::from_utf8(out).unwrap().contains("01001001"));
}

#[test]
fn exists_and_name_and_row_boundaries() {
    assert!(cep_exists(1_001_001));
    assert!(cep_exists(50_100_001));
    assert!(cep_exists(86_130_387));
    assert!(cep_exists(99_990_972));

    assert!(!cep_exists(0));
    assert!(!cep_exists(1_001_000));
    assert!(!cep_exists(99_999_999));
    assert!(!cep_exists(150_000_000));

    let street_count = u32at(NAMES_INDEX, 0);
    let hood_count = u32at(NAMES_INDEX, 4);
    assert_eq!(lookup_name(0, false), None);
    assert_eq!(lookup_name(0, true), None);
    assert_eq!(lookup_name(street_count + 1, false), None);
    assert_eq!(lookup_name(hood_count + 1, true), None);
    assert!(lookup_name(1, false).is_some());
    assert!(lookup_name(1, true).is_some());

    let mut cache = None;
    assert!(lookup_row(1_001_001, &mut cache).is_some());
    assert!(lookup_row(1_001_002, &mut cache).is_some());
    assert_eq!(lookup_row(1_001_000, &mut cache), None);
    assert_eq!(lookup_row(99_999_999, &mut cache), None);
}

#[test]
fn cli_modes_and_errors() {
    let (rc, out, err) = cli("cep", &["-e"]);
    assert_eq!(rc, 1);
    assert!(out.is_empty());
    assert!(err.is_empty());

    let (rc, out, err) = cli("cep", &["--exists"]);
    assert_eq!(rc, 1);
    assert!(out.is_empty());
    assert!(err.is_empty());

    let (rc, out, err) = cli("cep", &[]);
    assert_eq!(rc, 1);
    assert!(out.is_empty());
    assert_eq!(err, "CEP deve ter oito dígitos (hífen opcional)\n");

    let (rc, out, err) = cli("/usr/local/bin/cep-exists", &["01001001", "86130387"]);
    assert_eq!(rc, 0);
    assert!(out.is_empty());
    assert!(err.is_empty());

    let (rc, out, err) = cli("cep", &["--exists", "01001001", "99999999", "abc"]);
    assert_eq!(rc, 1);
    assert_eq!(out, "99999999\nabc\n");
    assert!(err.is_empty());

    let (rc, out, err) = cli(
        "cep",
        &["01001001", "01001-002", "99999999", "123", "86130387"],
    );
    assert_eq!(rc, 1);
    assert!(err.is_empty());
    let lines: Vec<&str> = out.lines().collect();
    assert_eq!(lines.len(), 5);
    assert!(lines[0].contains("\"Praça da Sé\""));
    assert_eq!(lines[2], format_null("99999999"));
    assert_eq!(lines[3], format_null("123"));
    assert!(lines[4].contains("\"logradouro\":null,\"bairro\":null"));

    let (rc, out, err) = cli("cep", &["01001001", "50100001"]);
    assert_eq!(rc, 0);
    assert_eq!(out.lines().count(), 2);
    assert!(err.is_empty());

    // Error branches for cidades, search, prefix, limit
    for bad_args in [
        &["cidades", "--uf"][..],
        &["cidades", "--ddd", "xx"],
        &["cidades", "--q"],
        &["cidades", "--ibge", "xx"],
        &["cidades", "--bogus"],
        &["search", "--uf"],
        &["search", "--ddd", "xx"],
        &["search", "--cidade"],
        &["search", "--ibge", "xx"],
        &["search", "--limit", "xx"],
        &["--prefix"],
        &["--limit", "xx"],
    ] {
        let (rc, _, err) = cli("cep", bad_args);
        assert_eq!(rc, 1, "expected error for {bad_args:?}");
        assert!(!err.is_empty(), "expected stderr for {bad_args:?}");
    }
}

#[test]
fn cli_formats_prefix_and_city_filters() {
    let (rc, tsv, _) = cli("cep", &["--tsv", "01001001"]);
    assert_eq!(rc, 0);
    let cols: Vec<&str> = tsv.trim_end().split('\t').collect();
    assert_eq!(cols.len(), 7);
    assert_eq!(cols[0], "01001001");
    assert_eq!(cols[2], "SP");

    let (rc, csv, _) = cli("cep", &["--csv", "01001001"]);
    assert_eq!(rc, 0);
    assert!(csv.starts_with("01001001,São Paulo,SP,3550308,11,"));

    let (rc, pretty, _) = cli("cep", &["--pretty", "01001001"]);
    assert_eq!(rc, 0);
    assert!(pretty.contains("\n  \"cep\": \"01001001\""));

    let (rc, pref, err) = cli("cep", &["--prefix", "01001", "--limit", "5"]);
    assert_eq!(rc, 0);
    assert!(err.is_empty());
    let lines: Vec<&str> = pref.lines().collect();
    assert_eq!(lines.len(), 5);
    assert!(lines[0].contains("\"01001"));

    let (rc, _, err) = cli("cep", &["--prefix", "abc"]);
    assert_eq!(rc, 1);
    assert!(!err.is_empty());

    let (rc, out, err) = cli("cep", &["cidades", "--uf", "PR", "--ddd", "44", "--q", "maringa"]);
    assert_eq!(rc, 0);
    assert!(err.is_empty());
    let val: serde_json::Value = serde_json::from_str(&out).unwrap();
    let arr = val.as_array().unwrap();
    assert_eq!(arr.len(), 1);
    assert_eq!(arr[0]["ibge"], 4_115_200);

    let (rc, out, err) = cli("cep", &["cidades", "--ibge", "3550308"]);
    assert_eq!(rc, 0);
    assert!(err.is_empty());
    let sp: serde_json::Value = serde_json::from_str(&out).unwrap();
    assert_eq!(sp["municipio"], "São Paulo");
    assert_eq!(sp["ddd"], 11);

    let (rc, _, err) = cli("cep", &["cidades", "--ibge", "9999999"]);
    assert_eq!(rc, 1);
    assert!(!err.is_empty());
}

#[test]
fn real_binary_smoke_and_stdin() {
    let exe = env!("CARGO_BIN_EXE_cep");

    let h = Command::new(exe).arg("--help").output().unwrap();
    assert_eq!(h.status.code(), Some(0));
    assert_eq!(String::from_utf8(h.stdout).unwrap(), HELP_TEXT);

    let v = Command::new(exe).arg("--version").output().unwrap();
    assert_eq!(v.status.code(), Some(0));
    assert_eq!(String::from_utf8(v.stdout).unwrap(), format!("cep {VERSION}\n"));

    let e = Command::new(exe)
        .args(["--exists", "01001001", "99999999"])
        .output()
        .unwrap();
    assert_eq!(e.status.code(), Some(1));
    assert_eq!(String::from_utf8(e.stdout).unwrap(), "99999999\n");

    let l = Command::new(exe)
        .args(["01001001", "86130387"])
        .output()
        .unwrap();
    assert_eq!(l.status.code(), Some(0));
    assert_eq!(String::from_utf8(l.stdout).unwrap().lines().count(), 2);

    // Pipe via implicit stdin (with blank line)
    let mut child = Command::new(exe)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .as_mut()
        .unwrap()
        .write_all(b"01001001\n\n86130387\n")
        .unwrap();
    let out = child.wait_with_output().unwrap();
    assert_eq!(out.status.code(), Some(0));
    assert_eq!(String::from_utf8(out.stdout).unwrap().lines().count(), 2);

    // Explicit `-` stdin flag
    let mut child = Command::new(exe)
        .arg("-")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.as_mut().unwrap().write_all(b"01001001\n").unwrap();
    let out = child.wait_with_output().unwrap();
    assert_eq!(out.status.code(), Some(0));
    assert_eq!(String::from_utf8(out.stdout).unwrap().lines().count(), 1);

    let s = Command::new(exe).arg("stats").output().unwrap();
    assert_eq!(s.status.code(), Some(0));
    assert!(s.stderr.is_empty());
    let s_val: serde_json::Value = serde_json::from_slice(&s.stdout).unwrap();
    assert_eq!(s_val["totalCities"], 5571);
    assert_eq!(s_val["totalStates"], 27);

    let c = Command::new(exe).arg("cidades").output().unwrap();
    assert_eq!(c.status.code(), Some(0));
    assert!(c.stderr.is_empty());
    let c_val: serde_json::Value = serde_json::from_slice(&c.stdout).unwrap();
    assert_eq!(c_val.as_array().unwrap().len(), 5571);
}

#[test]
fn cli_stats_and_cidades_match_core_helpers() {
    let (dict, cities) = load_cities();
    let expected_stats = cep::compute_stats_json(&dict, &cities);
    let expected_cidades = cep::compute_cidades_json(&dict, &cities);

    let (rc_s, out_s, err_s) = cli("cep", &["stats"]);
    assert_eq!(rc_s, 0);
    assert!(err_s.is_empty());
    assert_eq!(out_s, format!("{expected_stats}\n"));

    let (rc_c, out_c, err_c) = cli("cep", &["cidades"]);
    assert_eq!(rc_c, 0);
    assert!(err_c.is_empty());
    assert_eq!(out_c, format!("{expected_cidades}\n"));

    let (rc_ex, out_ex, err_ex) = cli("cep-exists", &["stats", "cidades"]);
    assert_eq!(rc_ex, 1);
    assert!(err_ex.is_empty());
    assert_eq!(out_ex, "stats\ncidades\n");
}

#[test]
fn text_search_with_filters_and_edges() {
    let (rc, out, err) = cli("cep", &["search", "Praca da Se", "--limit", "5"]);
    assert_eq!(rc, 0);
    assert!(err.is_empty());
    assert!(out.contains("01001001") || out.contains("Praça da Sé"));

    let (rc, out, err) = cli(
        "cep",
        &[
            "search", "Maringa", "--uf", "PR", "--ddd", "44", "--cidade", "maringa", "--limit",
            "3", "--tsv",
        ],
    );
    assert_eq!(rc, 0);
    assert!(err.is_empty());
    assert_eq!(out.lines().count(), 3);

    let (rc, out, err) = cli("cep", &["search", "Praca da Se", "--csv", "--limit", "1"]);
    assert_eq!(rc, 0);
    assert!(err.is_empty());
    assert_eq!(out.lines().count(), 1);

    let (rc, out, err) = cli("cep", &["search", "Praca da Se", "--pretty", "--limit", "1"]);
    assert_eq!(rc, 0);
    assert!(err.is_empty());
    assert!(out.contains("\n  \"cep\":"));

    let (rc, out, err) = cli("cep", &["search", "--ibge", "3550308", "--limit", "2"]);
    assert_eq!(rc, 0);
    assert!(err.is_empty());
    assert_eq!(out.lines().count(), 2);

    let (rc, _, err) = cli("cep", &["search"]);
    assert_eq!(rc, 1);
    assert!(!err.is_empty());

    // Core search edge branches
    let (dict, cities) = load_cities();
    assert!(search_ceps(&SearchFilter::default(), &dict, &cities, 5, OutputFormat::Json).is_empty());
    assert!(
        search_ceps(
            &SearchFilter {
                query: Some("Se"),
                ..Default::default()
            },
            &dict,
            &cities,
            0,
            OutputFormat::Json
        )
        .is_empty()
    );
    assert!(
        search_ceps(
            &SearchFilter {
                uf: Some("ZZ"),
                ..Default::default()
            },
            &dict,
            &cities,
            5,
            OutputFormat::Json
        )
        .is_empty()
    );
    assert!(
        search_ceps(
            &SearchFilter {
                query: Some("zzzzqqqqnonexistent"),
                ..Default::default()
            },
            &dict,
            &cities,
            5,
            OutputFormat::Json
        )
        .is_empty()
    );
    // Query matching single rare CEP finishes full bucket loop
    let rare = search_ceps(
        &SearchFilter {
            query: Some("Praça da Sé 108"),
            ..Default::default()
        },
        &dict,
        &cities,
        50,
        OutputFormat::Json,
    );
    assert!(!rare.is_empty());
}

#[test]
fn fixture_one_cep_per_city_matches_exact_json() {
    let fixture = load_fixture();
    let (_dict, cities) = load_cities();
    assert_eq!(fixture.len(), cities.len(), "expected exactly 1 CEP per city");

    let ceps: Vec<String> = fixture.iter().map(|(c, _)| c.clone()).collect();
    let mut ex_out = Vec::new();
    let mut ex_err = Vec::new();
    let rc_ex = run_cli("cep-exists", &ceps, &mut ex_out, &mut ex_err);
    assert_eq!(rc_ex, 0);
    assert!(ex_out.is_empty());
    assert!(ex_err.is_empty());

    let mut lk_out = Vec::new();
    let mut lk_err = Vec::new();
    let rc_lk = run_cli("cep", &ceps, &mut lk_out, &mut lk_err);
    assert_eq!(rc_lk, 0);
    assert!(lk_err.is_empty());

    let got_lines: Vec<&str> = std::str::from_utf8(&lk_out).unwrap().lines().collect();
    assert_eq!(got_lines.len(), fixture.len());
    for ((cep, expected), got) in fixture.iter().zip(got_lines.iter()) {
        assert_eq!(*got, expected.as_str(), "mismatch for city CEP {cep}");
    }
    assert!(!text(&load_cities().0, cities[0].municipio).is_empty());
}

#[test]
fn prop_bitmap_matches_lookup_and_exists() {
    let mut rng = Rng(0x2026_1225_cafe_babe);
    let mut cache = None;
    for _ in 0..1_500 {
        let cep = rng.range(100_000_000);
        let s = format!("{cep:08}");
        let ex = cep_exists(cep);
        let row_found = lookup_row(cep, &mut cache).is_some();
        assert_eq!(ex, row_found, "bitmap vs rows mismatch for {s}");

        let (rc, out, err) = cli("cep", &["-e", &s]);
        assert!(err.is_empty());
        if ex {
            assert_eq!(rc, 0);
            assert!(out.is_empty());
        } else {
            assert_eq!(rc, 1);
            assert_eq!(out, format!("{s}\n"));
        }
    }
}

#[test]
fn prop_hyphen_invariance_and_invalid_inputs() {
    let mut rng = Rng(0xdead_beef_1234_5678);
    for _ in 0..1_000 {
        let cep = rng.range(100_000_000);
        let raw = format!("{cep:08}");
        let mut with_hyphens = String::new();
        for ch in raw.chars() {
            if rng.range(3) == 0 {
                with_hyphens.push('-');
            }
            with_hyphens.push(ch);
        }
        assert_eq!(parse_cep(&raw), parse_cep(&with_hyphens));
    }

    let alphabet = b"abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ!@#$% ";
    for _ in 0..500 {
        let len = rng.range(12);
        let mut s = String::new();
        for _ in 0..len {
            let b = alphabet[rng.range(alphabet.len())];
            s.push(b as char);
        }
        if s.chars().all(|c| c == '-') {
            s.push('x');
        }
        assert_eq!(parse_cep(&s), None);
        let (rc_e, out_e, _) = cli("cep", &["--exists", &s]);
        assert_eq!(rc_e, 1);
        assert_eq!(out_e, format!("{s}\n"));
        let (rc_l, out_l, _) = cli("cep", &[&s]);
        assert_eq!(rc_l, 1);
        assert_eq!(out_l, format!("{}\n", format_null(&s)));
    }
}

#[test]
fn prop_quote_round_trips_valid_json_string() {
    let mut rng = Rng(0x0123_4567_89ab_cdef);
    for _ in 0..1_000 {
        let len = rng.range(40);
        let mut s = String::new();
        for _ in 0..len {
            s.push(rng.range(128) as u8 as char);
        }
        let q = quote(&s);
        assert!(q.starts_with('"') && q.ends_with('"'));
        assert!(!q.chars().any(|c| c < ' '));
        let inner = &q[1..q.len() - 1];
        let mut decoded = String::new();
        let mut chars = inner.chars();
        while let Some(c) = chars.next() {
            if c == '\\' {
                match chars.next().unwrap() {
                    '"' => decoded.push('"'),
                    '\\' => decoded.push('\\'),
                    'n' => decoded.push('\n'),
                    'r' => decoded.push('\r'),
                    't' => decoded.push('\t'),
                    'u' => {
                        let hex: String = chars.by_ref().take(4).collect();
                        decoded.push(u8::from_str_radix(&hex, 16).unwrap() as char);
                    }
                    other => panic!("unexpected escape: \\{other}"),
                }
            } else {
                decoded.push(c);
            }
        }
        assert_eq!(decoded, s);
    }
}

#[test]
fn prop_random_multi_cep_batches() {
    let fixture = load_fixture();
    let mut rng = Rng(0xfedc_ba98_7654_3210);
    for _ in 0..300 {
        let batch_len = 1 + rng.range(10);
        let mut args = Vec::with_capacity(batch_len);
        let mut expected_invalid = Vec::new();
        for _ in 0..batch_len {
            match rng.range(3) {
                0 => {
                    let (cep, _) = &fixture[rng.range(fixture.len())];
                    args.push(cep.clone());
                }
                1 => {
                    let cep = rng.range(100_000_000);
                    let s = format!("{cep:08}");
                    if !cep_exists(cep) {
                        expected_invalid.push(s.clone());
                    }
                    args.push(s);
                }
                _ => {
                    let bad = format!("bad{}", rng.range(1000));
                    expected_invalid.push(bad.clone());
                    args.push(bad);
                }
            }
        }
        let refs: Vec<&str> = args.iter().map(String::as_str).collect();
        let mut ex_args = vec!["--exists"];
        ex_args.extend(refs.iter().copied());
        let (rc_e, out_e, err_e) = cli("cep", &ex_args);
        assert!(err_e.is_empty());
        assert_eq!(rc_e, if expected_invalid.is_empty() { 0 } else { 1 });
        let expected_out = if expected_invalid.is_empty() {
            String::new()
        } else {
            format!("{}\n", expected_invalid.join("\n"))
        };
        assert_eq!(out_e, expected_out);

        let (rc_l, out_l, err_l) = cli("cep", &refs);
        assert!(err_l.is_empty());
        assert_eq!(rc_l, if expected_invalid.is_empty() { 0 } else { 1 });
        assert_eq!(out_l.lines().count(), batch_len);
    }
}

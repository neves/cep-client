use std::io::{BufRead, IsTerminal};

fn read_stdin_lines() -> Vec<String> {
    let stdin = std::io::stdin();
    let mut out = Vec::new();
    for line in stdin.lock().lines().map_while(Result::ok) {
        let trimmed = line.trim();
        if !trimmed.is_empty() {
            out.push(trimmed.to_owned());
        }
    }
    out
}

fn main() {
    let mut raw = std::env::args();
    let argv0 = raw.next().unwrap_or_default();
    let mut args: Vec<String> = raw.collect();

    let is_special = args.first().is_some_and(|a| {
        matches!(
            a.as_str(),
            "-h" | "--help" | "-v" | "--version" | "-s" | "--serve" | "stats" | "cidades" | "search"
        )
    });
    let has_prefix = args.iter().any(|a| a == "--prefix");

    if let Some(pos) = args.iter().position(|a| a == "-") {
        args.remove(pos);
        args.extend(read_stdin_lines());
    } else if !is_special && !has_prefix {
        let has_cep_arg = args.iter().any(|a| !a.starts_with('-'));
        if !has_cep_arg && !std::io::stdin().is_terminal() {
            args.extend(read_stdin_lines());
        }
    }

    let mut stdout = std::io::stdout();
    let mut stderr = std::io::stderr();
    std::process::exit(cep::run_cli(&argv0, &args, &mut stdout, &mut stderr));
}

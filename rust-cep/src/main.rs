fn main() {
    let mut raw = std::env::args();
    let argv0 = raw.next().unwrap_or_default();
    let args: Vec<String> = raw.collect();
    let mut stdout = std::io::stdout();
    let mut stderr = std::io::stderr();
    std::process::exit(cep::run_cli(&argv0, &args, &mut stdout, &mut stderr));
}

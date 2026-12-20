fn main() {
    let argv: Vec<String> = std::env::args().skip(1).collect();
    let code = match ntiso::parse(&argv).and_then(|a| ntiso::run(&a)) {
        Ok(()) => 0,
        Err(e) => {
            eprintln!("ntiso: {e}");
            1
        }
    };
    std::process::exit(code);
}

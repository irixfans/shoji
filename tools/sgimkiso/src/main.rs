fn main() {
    let argv: Vec<String> = std::env::args().skip(1).collect();
    let code = match sgimkiso::parse(&argv).and_then(|a| sgimkiso::run(&a)) {
        Ok(()) => 0,
        Err(e) => {
            eprintln!("sgimkiso: {e}");
            1
        }
    };
    std::process::exit(code);
}

//! `ajazz`: offline decoder for saved AJAZZ / AULA battery replies.
//! Run `ajazz --help` for usage. All logic is in the library (`lib.rs`).

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let stdin = std::io::stdin().lock();
    let code = ajazz_cli::run(&args, stdin, &mut std::io::stdout(), &mut std::io::stderr());
    std::process::exit(code);
}

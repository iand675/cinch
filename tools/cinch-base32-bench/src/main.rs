fn main() {
    if let Err(error) = cinch_base32_bench::run(std::env::args().skip(1).collect()) {
        eprintln!("cinch-base32-bench: {error}");
        std::process::exit(1);
    }
}

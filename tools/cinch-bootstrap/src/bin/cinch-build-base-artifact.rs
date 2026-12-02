fn main() {
    if let Err(error) = cinch_bootstrap::base_artifact::cli(&std::env::args().skip(1).collect::<Vec<_>>()) {
        eprintln!("{error}");
        std::process::exit(1);
    }
}

use goat_jobs::schedule;
fn main() {
    if let Err(error) = schedule::args::parse_args_from(std::env::args().skip(1))
        .and_then(|a| schedule::run(a, None))
    {
        eprintln!("error: {error}");
        std::process::exit(1);
    }
}

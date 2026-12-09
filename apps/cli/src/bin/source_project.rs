use goat_jobs::source;
fn main() {
    if let Err(error) =
        source::parse_args(std::env::args().skip(1).collect()).and_then(|args| source::run(&args))
    {
        eprintln!("error: STL could not be converted: {error}");
        std::process::exit(1);
    }
}

use goat_jobs::calibration;
fn main() {
    if let Err(error) = calibration::parse_args(std::env::args().skip(1))
        .and_then(calibration::run)
        .map(|report| println!("{report:#}"))
    {
        eprintln!("error: {error}");
        std::process::exit(1);
    }
}

// mimalloc is a C library; WASM builds keep the target's own allocator.
#[cfg(not(target_family = "wasm"))]
#[global_allocator]
static ALLOCATOR: mimalloc::MiMalloc = mimalloc::MiMalloc;
#[cfg(target_family = "wasm")]
mod wasm_alloc;
#[cfg(target_family = "wasm")]
#[global_allocator]
static ALLOCATOR: wasm_alloc::Cached = wasm_alloc::Cached::new();

use goat_jobs::pack;
fn main() {
    if std::env::args().nth(1).as_deref() == Some("--benchmark") {
        println!("{}", pack::benchmark::run());
        return;
    }
    if let Err(error) = pack::args::parse_args_from(std::env::args().skip(1)).and_then(pack::run) {
        eprintln!("error: {error}");
        std::process::exit(1);
    }
}

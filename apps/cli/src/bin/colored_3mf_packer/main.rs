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
// Free runs with an isolated, in-memory WASI filesystem. Convert STL before parsing
// the normal pack command; a 3MF provided by the user never goes through this path.
#[cfg(target_family = "wasm")]
fn prepare_stl() -> goat_jobs::AppResult<()> {
    use goat_packer::{colored_packer::load_printer_profile, support_model::flavour::Flavour};
    use std::path::Path;
    let profile = load_printer_profile(Path::new("/job/profile.json"))?;
    goat_jobs::source::from_template(
        Path::new("/job/template.3mf"),
        &std::fs::read("/job/input.stl")?,
        Path::new("model.stl"),
        Path::new("/job/input.3mf"),
        profile.edge_margin_mm,
        profile.gui_flavour.as_ref().and_then(|f| Flavour::from_name(&f.to_string())),
        None,
    )
}

fn main() {
    if std::env::args().nth(1).as_deref() == Some("--benchmark") {
        println!("{}", pack::benchmark::run());
        return;
    }
    let args = std::env::args().skip(1);
    #[cfg(target_family = "wasm")]
    let args = {
        let mut args = args.peekable();
        if args.peek().map(String::as_str) == Some("--web-stl") {
            args.next();
            if let Err(error) = prepare_stl() {
                eprintln!("error: {error}");
                std::process::exit(1);
            }
        }
        args
    };
    let run = |args| {
        #[cfg(target_family = "wasm")]
        if let Ok(task) = std::env::var("GOAT_WORKER_TASK") {
            return pack::web_tasks::execute(args, &task);
        }
        pack::run(args).map(|_| ())
    };
    if let Err(error) = pack::args::parse_args_from(args).and_then(run) {
        eprintln!("error: {error}");
        std::process::exit(1);
    }
}

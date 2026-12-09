//! Optional Linux deployment adapter for *external slicers*, never for packing. The worker
//! and this supervisor share only a Unix socket. The supervisor has no DB/storage credentials;
//! the slicer sees neither socket and only the requesting job's subdirectory of the volume.
#[cfg(unix)]
mod unix;
fn main() -> anyhow::Result<()> {
    #[cfg(unix)]
    {
        std::process::exit(unix::main()?);
    }
    #[cfg(not(unix))]
    anyhow::bail!("The deployment sandbox requires Unix")
}

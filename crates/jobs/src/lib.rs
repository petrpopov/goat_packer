//! File-oriented printing operations shared by the CLI and the web worker.
//! All inputs and scratch paths belong to the caller; no operation changes the process cwd.
pub type AppResult<T> = Result<T, Box<dyn std::error::Error + Send + Sync>>;
pub mod pack;
pub mod schedule;
pub mod calibration;
pub mod source;

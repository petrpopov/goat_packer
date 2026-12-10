//! Optional execution context for an embedded job. CLI callers need no context. Install one
//! on each thread of a private Rayon pool: overlapping jobs must never share progress or cwd.
use serde_json::Value;
use std::{
    cell::RefCell,
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Instant,
};
#[derive(Clone)]
pub struct Execution {
    pub on_event: Arc<dyn Fn(Value) + Send + Sync>,
    pub cancelled: Arc<AtomicBool>,
    pub deadline: Instant,
    pub directory: PathBuf,
    /// False in every HTTP worker, including the local server.
    pub allow_processes: bool,
}
thread_local! { static CURRENT: RefCell<Option<Execution>> = const { RefCell::new(None) }; }
impl Execution {
    pub fn enter<T>(&self, f: impl FnOnce() -> T) -> T {
        struct Restore(Option<Execution>);
        impl Drop for Restore {
            fn drop(&mut self) {
                CURRENT.replace(self.0.take());
            }
        }
        let _restore = Restore(CURRENT.replace(Some(self.clone())));
        f()
    }
}
pub fn observed() -> bool {
    CURRENT.with_borrow(Option::is_some)
}
pub fn event(value: Value) {
    CURRENT.with_borrow(|cx| match cx {
        Some(cx) => (cx.on_event)(value),
        None => eprintln!("{value}"),
    });
}
pub fn stopped() -> bool {
    CURRENT.with_borrow(|cx| {
        cx.as_ref()
            .is_some_and(|cx| cx.cancelled.load(Ordering::Relaxed) || Instant::now() >= cx.deadline)
    })
}
/// Cooperative boundary for infallible geometry kernels. Rayon propagates unwinds to the
/// pool owner; destructors still run. Never unwind through I/O cleanup or an FFI callback.
#[derive(Debug)]
pub struct JobStopped;
pub fn checkpoint() {
    if stopped() {
        std::panic::resume_unwind(Box::new(JobStopped));
    }
}
pub fn directory() -> Option<PathBuf> {
    CURRENT.with_borrow(|cx| cx.as_ref().map(|cx| cx.directory.clone()))
}

pub fn processes_allowed() -> bool {
    CURRENT.with_borrow(|cx| cx.as_ref().is_none_or(|cx| cx.allow_processes))
}

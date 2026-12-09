use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use std::{
    env, fs,
    io::{ErrorKind, Read, Write},
    os::unix::{
        fs::PermissionsExt,
        net::{UnixListener, UnixStream},
    },
    path::Path,
    process::{Command, Stdio},
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
    thread,
    time::{Duration, Instant},
};
const SOCKET: &str = "/run/goat/slicer.sock";
const ROOT: &str = "/scratch";
const MAX: u64 = 64 << 10;
#[derive(Serialize, Deserialize)]
struct Slice {
    kind: String,
    job: String,
    args: Vec<String>,
}
impl Slice {
    fn validate(&self) -> Result<()> {
        ensure!(
            matches!(self.kind.as_str(), "orca" | "bambu"),
            "unknown slicer"
        );
        ensure!(
            self.job.starts_with("job-")
                && (5..=64).contains(&self.job.len())
                && self
                    .job
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || c == b'-'),
            "invalid job"
        );
        ensure!(self.args.len() <= 128, "too many slicer options");
        Ok(())
    }
}
#[derive(Serialize, Deserialize)]
struct Reply {
    code: i32,
    out: String,
    err: String,
}
fn write<T: Serialize>(s: &mut UnixStream, v: &T) -> Result<()> {
    let b = serde_json::to_vec(v)?;
    s.write_all(&(b.len() as u32).to_be_bytes())?;
    s.write_all(&b)?;
    Ok(())
}
fn read<T: serde::de::DeserializeOwned>(s: &mut UnixStream, limit: u64) -> Result<T> {
    let mut n = [0; 4];
    s.read_exact(&mut n)?;
    let n = u32::from_be_bytes(n) as u64;
    ensure!(n <= limit, "frame too large");
    let mut b = vec![0; n as usize];
    s.read_exact(&mut b)?;
    Ok(serde_json::from_slice(&b)?)
}
fn tail(mut r: impl Read) -> Result<String> {
    let mut buf = [0; 8192];
    let mut bytes = Vec::new();
    loop {
        let n = r.read(&mut buf)?;
        if n == 0 {
            break;
        }
        let extra = (bytes.len() + n).saturating_sub(MAX as usize);
        bytes.drain(..extra);
        bytes.extend_from_slice(&buf[..n]);
    }
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}
struct Container(String);
impl Drop for Container {
    fn drop(&mut self) {
        let _ = Command::new("docker")
            .args(["rm", "-f", &self.0])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    }
}
fn run(stream: &mut UnixStream) -> Result<Reply> {
    stream.set_read_timeout(Some(Duration::from_secs(5)))?;
    let r: Slice = read(stream, MAX)?;
    r.validate()?;
    let image = env::var(format!("RUNNER_{}_IMAGE", r.kind.to_uppercase()))?;
    let volume = env::var("JOB_VOLUME")?;
    let dir = format!("{ROOT}/{}", r.job);
    let mount = format!(
        "type=volume,source={volume},volume-subpath={},target={dir},volume-nocopy",
        r.job
    );
    let timeout = env::var("JOB_TIMEOUT_SECONDS")?.parse::<u64>()?;
    let guard = Container(format!("goat-slice-{}", uuid::Uuid::new_v4()));
    let mut child = Command::new("docker")
        .args([
            "run",
            "--rm",
            "--pull=never",
            "--name",
            &guard.0,
            "--init",
            "--network=none",
            "--read-only",
            "--cap-drop=ALL",
            "--security-opt=no-new-privileges",
            "--pids-limit=512",
            "--log-driver=none",
            "--user=1000:1000",
            "--cpus",
            &env::var("WORKER_CPUS")?,
            "--memory",
            &format!("{}m", env::var("WORKER_MEMORY_MIB")?),
            "--mount",
            &mount,
            "--workdir",
            &dir,
            "--env",
            "HOME=/tmp/home",
            "--tmpfs",
            "/tmp:rw,nosuid,nodev,size=512m,mode=1777",
            "--entrypoint",
            "/usr/bin/timeout",
            &image,
            "--kill-after=5",
            &timeout.to_string(),
            "/usr/local/bin/slicer",
        ])
        .args(&r.args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    let o = child.stdout.take().unwrap();
    let e = child.stderr.take().unwrap();
    let out = thread::spawn(move || tail(o));
    let err = thread::spawn(move || tail(e));
    stream.set_nonblocking(true)?;
    let start = Instant::now();
    let status = loop {
        if let Some(s) = child.try_wait()? {
            break s;
        }
        let mut b = [0];
        if !matches!(stream.read(&mut b),Err(e) if e.kind()==ErrorKind::WouldBlock)
            || start.elapsed().as_secs() > timeout + 20
        {
            drop(guard);
            let _ = child.kill();
            let _ = child.wait();
            anyhow::bail!("client disconnected or slice timed out")
        }
        thread::sleep(Duration::from_millis(150));
    };
    stream.set_nonblocking(false)?;
    Ok(Reply {
        code: status.code().unwrap_or(1),
        out: out.join().map_err(|_| anyhow::anyhow!("pipe reader"))??,
        err: err.join().map_err(|_| anyhow::anyhow!("pipe reader"))??,
    })
}
fn serve() -> Result<i32> {
    if Path::new(SOCKET).exists() {
        fs::remove_file(SOCKET)?
    }
    let listener = UnixListener::bind(SOCKET)?;
    fs::set_permissions(SOCKET, fs::Permissions::from_mode(0o666))?;
    let count = Arc::new(AtomicUsize::new(0));
    let cap = env::var("SANDBOX_SLOTS")
        .unwrap_or_else(|_| "1".into())
        .parse::<usize>()?;
    for stream in listener.incoming() {
        let mut s = stream?;
        if count.fetch_add(1, Ordering::Relaxed) >= cap {
            count.fetch_sub(1, Ordering::Relaxed);
            continue;
        }
        let c = count.clone();
        thread::spawn(move || {
            let r = run(&mut s).unwrap_or_else(|e| Reply {
                code: 1,
                out: String::new(),
                err: e.to_string(),
            });
            let _ = write(&mut s, &r);
            c.fetch_sub(1, Ordering::Relaxed);
        });
    }
    Ok(0)
}
pub fn main() -> Result<i32> {
    let mut args = env::args();
    let exe = args.next().unwrap();
    if exe.ends_with("goat-slicer-sandbox") && args.next().as_deref() == Some("serve") {
        return serve();
    }
    let dir = env::current_dir()?;
    ensure!(dir.parent() == Some(Path::new(ROOT)), "not in job workdir");
    let r = Slice {
        kind: Path::new(&exe)
            .parent()
            .and_then(Path::file_name)
            .context("unknown slicer")?
            .to_string_lossy()
            .into_owned(),
        job: dir.file_name().unwrap().to_string_lossy().into_owned(),
        args: env::args().skip(1).collect(),
    };
    r.validate()?;
    let mut s = UnixStream::connect(SOCKET)?;
    write(&mut s, &r)?;
    let r: Reply = read(&mut s, MAX * 16)?;
    print!("{}", r.out);
    eprint!("{}", r.err);
    Ok(r.code)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_one_job_and_a_known_slicer() {
        for name in ["../job-a", "job-a/other", "job-a,readonly", "job-a\n"] {
            assert!(
                Slice {
                    kind: "orca".into(),
                    job: name.into(),
                    args: vec![]
                }
                .validate()
                .is_err()
            )
        }
        assert!(
            Slice {
                kind: "orca".into(),
                job: "job-a123B".into(),
                args: vec![]
            }
            .validate()
            .is_ok()
        )
    }
    #[test]
    fn frames_have_a_size_limit() {
        let (mut a, mut b) = UnixStream::pair().unwrap();
        a.write_all(&90000u32.to_be_bytes()).unwrap();
        assert!(read::<Slice>(&mut b, MAX).is_err())
    }
}

//! tinyrust on a host with std (macOS, Linux): the cross compiler, for
//! development, tests and the differential harness (harness/). The same
//! driver as the ports' (src/driver.rs). `--target NAME` picks a built-in
//! target, `--target FILE.json` reads a rustc target spec; the default is
//! thumbv7em-unknown-linux-musleabi.

use tinyrust::driver;
use tinyrust::sys::{Errno, FileAt, Sys, EIO};
use tinyrust::target::{self, Target};
use std::io::Write;

struct HostSys;

/// A host file buffered in memory for offset reads (`std.rmeta`, etc.).
/// Avoids thousands of small `pread` syscalls on host builds; board ports
/// keep their own lazy `FileAt` implementations.
struct HostFile(Vec<u8>);

impl FileAt for HostFile {
    fn len(&mut self) -> u64 {
        self.0.len() as u64
    }

    fn read_at(&mut self, off: u64, buf: &mut [u8]) -> Result<(), Errno> {
        let start = usize::try_from(off).map_err(|_| EIO)?;
        let end = start.checked_add(buf.len()).ok_or(EIO)?;
        let slice = self.0.get(start..end).ok_or(EIO)?;
        buf.copy_from_slice(slice);
        Ok(())
    }
}

fn errno(e: std::io::Error) -> Errno {
    Errno(e.raw_os_error().unwrap_or(EIO.0))
}

impl Sys for HostSys {
    fn open_at(&mut self, path: &str) -> Result<Box<dyn FileAt>, Errno> {
        let data = std::fs::read(path).map_err(errno)?;
        Ok(Box::new(HostFile(data)))
    }

    fn read_file(&mut self, path: &str) -> Result<Vec<u8>, Errno> {
        std::fs::read(path).map_err(errno)
    }

    fn write_file(&mut self, path: &str, data: &[u8]) -> Result<(), Errno> {
        std::fs::write(path, data).map_err(errno)
    }

    fn remove_file(&mut self, path: &str) -> Result<(), Errno> {
        match std::fs::remove_file(path) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(errno(e)),
            _ => Ok(()),
        }
    }

    fn stdout(&mut self, s: &[u8]) {
        let _ = std::io::stdout().write_all(s);
    }

    fn stderr(&mut self, s: &str) {
        let _ = std::io::stderr().write_all(s.as_bytes());
    }

    fn getenv(&mut self, name: &str) -> Option<String> {
        std::env::var(name).ok()
    }

    fn spawn_wait(&mut self, argv: &[&str], env: &[(&str, &str)]) -> Result<i32, Errno> {
        let (prog, args) = argv.split_first().ok_or(tinyrust::sys::EINVAL)?;
        let mut cmd = std::process::Command::new(prog);
        cmd.args(args);
        for (k, v) in env {
            cmd.env(k, v);
        }
        let st = cmd.status().map_err(errno)?;
        if let Some(c) = st.code() {
            return Ok(c);
        }
        #[cfg(unix)]
        {
            use std::os::unix::process::ExitStatusExt;
            if let Some(sig) = st.signal() {
                return Ok(128 + sig);
            }
        }
        Ok(255)
    }

    fn peak_kib(&mut self) -> u32 {
        0
    }

    fn now_us(&mut self) -> u64 {
        use std::sync::OnceLock;
        static T0: OnceLock<std::time::Instant> = OnceLock::new();
        T0.get_or_init(std::time::Instant::now).elapsed().as_micros() as u64
    }

    fn heap_stats(&mut self) -> Option<(usize, usize)> {
        None
    }

    fn exe_path(&mut self) -> Option<String> {
        std::env::current_exe().ok()?.to_str().map(String::from)
    }

    fn mkdir(&mut self, path: &str) -> Result<(), Errno> {
        match std::fs::create_dir(path) {
            Err(e) if e.kind() != std::io::ErrorKind::AlreadyExists => Err(errno(e)),
            _ => Ok(()),
        }
    }
}

/// `--target NAME|FILE.json`: the target, and `args` without the option
/// (up to a `--`: what follows is another program's, `-Z spawn`'s).
fn target(args: &mut Vec<String>) -> Result<&'static Target<'static>, String> {
    let mut t = None;
    let mut i = 0;
    while i < args.len() && args[i] != "--" {
        let v = if args[i] == "--target" {
            if i + 1 == args.len() {
                return Err(String::from("--target needs a target name or a target-spec JSON file"));
            }
            args.remove(i);
            args.remove(i)
        } else if let Some(v) = args[i].strip_prefix("--target=") {
            let v = String::from(v);
            args.remove(i);
            v
        } else {
            i += 1;
            continue;
        };
        t = Some(v);
    }
    let Some(v) = t else {
        return Ok(&target::THUMBV7EM_UNKNOWN_LINUX_MUSLEABI);
    };
    if v.ends_with(".json") {
        let text = std::fs::read_to_string(&v).map_err(|e| format!("cannot read {v}: {e}"))?;
        let name = std::path::Path::new(&v).file_stem().and_then(|s| s.to_str()).unwrap_or("");
        return target::parse_json(name, &text).map_err(|e| format!("{v}: {e}"));
    }
    target::builtin(&v).ok_or_else(|| {
        let names: Vec<&str> = target::BUILTIN.iter().map(|t| t.name).collect();
        format!("unknown target `{v}` (built in: {}; or a target-spec .json file)", names.join(", "))
    })
}

fn main() {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    let t = match target(&mut args) {
        Ok(t) => t,
        Err(e) => {
            eprintln!("tinyrust: error: {e}");
            std::process::exit(driver::EXIT_USAGE);
        }
    };
    let args: Vec<&str> = args.iter().map(|s| s.as_str()).collect();
    let st = driver::run(&mut HostSys, t, &args);
    let _ = std::io::stdout().flush();
    std::process::exit(st);
}

//! Self-hosted tinyrust entry point: single-crate binary combining the
//! compiler modules with a Linux/POSIX `Sys` implementation using std-lite
//! and `extern "C"` libc/librsrt calls.

pub mod borrowck;
pub mod codegen;
pub mod diag;
pub mod driver;
pub mod ir;
pub mod meta;
pub mod sema;
pub mod syntax;
pub mod sys;
pub mod target;
pub mod ty;
pub mod util;

use std::io::Write;
use crate::sys::{Errno, FileAt, Sys, EIO, EINVAL};
use crate::target::Target;

#[repr(C)]
struct Timespec {
    tv_sec: i64,
    tv_nsec: i32,
    _pad: i32,
}

extern "C" {
    fn rs_open(path: *const u8, len: usize, mode: u32) -> i32;
    fn rs_close(fd: i32) -> i32;
    fn rs_setenv(k: *const u8, klen: usize, v: *const u8, vlen: usize) -> i32;
    fn rs_readlink(path: *const u8, len: usize, out: *mut u8, cap: usize) -> i32;
    fn lseek(fd: i32, offset: i64, whence: i32) -> i64;
    fn pread(fd: i32, buf: *mut u8, count: usize, offset: i64) -> isize;
    fn fork() -> i32;
    fn execvp(file: *const u8, argv: *const *const u8) -> i32;
    fn _exit(code: i32) -> !;
    fn waitpid(pid: i32, status: *mut i32, options: i32) -> i32;
    fn pipe2(fds: *mut i32, flags: i32) -> i32;
    fn read(fd: i32, buf: *mut u8, count: usize) -> isize;
    fn write(fd: i32, buf: *const u8, count: usize) -> isize;
    fn __errno_location() -> *const i32;
    #[link_name = "__clock_gettime64"]
    fn clock_gettime(clk: i32, ts: *mut Timespec) -> i32;
}

const EINTR: i32 = 4;
const SEEK_END: i32 = 2;
const CLOCK_MONOTONIC: i32 = 1;
const O_CLOEXEC: i32 = 0o2000000;

fn last_errno() -> Errno {
    let e = unsafe { *__errno_location() };
    Errno(if e > 0 { e } else { EIO.0 })
}

fn errno(e: std::io::Error) -> Errno {
    Errno(e.raw_os_error().unwrap_or(EIO.0))
}

fn mono_us() -> u64 {
    let mut ts = Timespec { tv_sec: 0, tv_nsec: 0, _pad: 0 };
    if unsafe { clock_gettime(CLOCK_MONOTONIC, &mut ts) } == 0 {
        (ts.tv_sec as u64).wrapping_mul(1_000_000).wrapping_add((ts.tv_nsec as u64) / 1000)
    } else {
        0
    }
}

struct LinuxFile {
    fd: i32,
    size: u64,
}

impl Drop for LinuxFile {
    fn drop(&mut self) {
        if self.fd >= 0 {
            unsafe {
                rs_close(self.fd);
            }
        }
    }
}

impl FileAt for LinuxFile {
    fn len(&mut self) -> u64 {
        self.size
    }

    fn read_at(&mut self, off: u64, buf: &mut [u8]) -> Result<(), Errno> {
        let mut done = 0usize;
        while done < buf.len() {
            let pos = match off.checked_add(done as u64) {
                Some(v) if v <= i64::MAX as u64 => v as i64,
                _ => return Err(EINVAL),
            };
            let n = unsafe {
                pread(
                    self.fd,
                    buf.as_mut_ptr().add(done),
                    buf.len() - done,
                    pos,
                )
            };
            if n < 0 {
                let e = last_errno();
                if e.0 == EINTR {
                    continue;
                }
                return Err(e);
            }
            if n == 0 {
                return Err(EIO);
            }
            done += n as usize;
        }
        Ok(())
    }
}

struct LinuxSys {
    t0_us: u64,
}

impl Sys for LinuxSys {
    fn open_at(&mut self, path: &str) -> Result<Box<dyn FileAt>, Errno> {
        let b = path.as_bytes();
        if b.contains(&0) {
            return Err(EINVAL);
        }
        let fd = unsafe { rs_open(b.as_ptr(), b.len(), 0) };
        if fd < 0 {
            return Err(Errno(-fd));
        }
        let end = unsafe { lseek(fd, 0, SEEK_END) };
        if end < 0 {
            let e = last_errno();
            unsafe {
                rs_close(fd);
            }
            return Err(e);
        }
        Ok(Box::new(LinuxFile { fd, size: end as u64 }))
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
        if argv.is_empty() {
            return Err(EINVAL);
        }
        for &(k, v) in env {
            let kb = k.as_bytes();
            let vb = v.as_bytes();
            if kb.is_empty() || kb.contains(&0) || kb.contains(&b'=') || vb.contains(&0) {
                return Err(EINVAL);
            }
        }
        let mut cstrs: Vec<Vec<u8>> = Vec::with_capacity(argv.len());
        for &a in argv {
            if a.as_bytes().contains(&0) {
                return Err(EINVAL);
            }
            let mut b = Vec::with_capacity(a.len() + 1);
            b.extend_from_slice(a.as_bytes());
            b.push(0);
            cstrs.push(b);
        }
        let mut ptrs: Vec<*const u8> = Vec::with_capacity(cstrs.len() + 1);
        for c in &cstrs {
            ptrs.push(c.as_ptr());
        }
        ptrs.push(core::ptr::null());

        let _ = std::io::stdout().flush();
        let _ = std::io::stderr().flush();

        let mut pfd = [-1i32; 2];
        if unsafe { pipe2(pfd.as_mut_ptr(), O_CLOEXEC) } < 0 {
            return Err(last_errno());
        }

        let pid = unsafe { fork() };
        if pid < 0 {
            let e = last_errno();
            unsafe {
                rs_close(pfd[0]);
                rs_close(pfd[1]);
            }
            return Err(e);
        }
        if pid == 0 {
            unsafe {
                rs_close(pfd[0]);
            }
            for &(k, v) in env {
                let r = unsafe { rs_setenv(k.as_bytes().as_ptr(), k.len(), v.as_bytes().as_ptr(), v.len()) };
                if r < 0 {
                    let e = (-r).to_ne_bytes();
                    unsafe {
                        write(pfd[1], e.as_ptr(), e.len());
                        _exit(127);
                    }
                }
            }
            unsafe {
                execvp(ptrs[0], ptrs.as_ptr());
                let e = last_errno().0.to_ne_bytes();
                write(pfd[1], e.as_ptr(), e.len());
                _exit(127);
            }
        }
        unsafe {
            rs_close(pfd[1]);
        }
        let mut ebuf = [0u8; 4];
        let mut edone = 0usize;
        while edone < ebuf.len() {
            let n = unsafe { read(pfd[0], ebuf.as_mut_ptr().add(edone), ebuf.len() - edone) };
            if n < 0 {
                if last_errno().0 == EINTR {
                    continue;
                }
                break;
            }
            if n == 0 {
                break;
            }
            edone += n as usize;
        }
        unsafe {
            rs_close(pfd[0]);
        }
        let mut st: i32 = 0;
        loop {
            let w = unsafe { waitpid(pid, &mut st, 0) };
            if w < 0 {
                let e = last_errno();
                if e.0 == EINTR {
                    continue;
                }
                return Err(e);
            }
            break;
        }
        if edone == 4 {
            return Err(Errno(i32::from_ne_bytes(ebuf)));
        }
        if (st & 0x7f) == 0 {
            Ok((st >> 8) & 0xff)
        } else {
            Ok(128 + (st & 0x7f))
        }
    }

    fn peak_kib(&mut self) -> u32 {
        0
    }

    fn now_us(&mut self) -> u64 {
        mono_us().wrapping_sub(self.t0_us)
    }

    fn heap_stats(&mut self) -> Option<(usize, usize)> {
        None
    }

    fn exe_path(&mut self) -> Option<String> {
        let mut buf = vec![0u8; 4096];
        let p = b"/proc/self/exe";
        let n = unsafe { rs_readlink(p.as_ptr(), p.len(), buf.as_mut_ptr(), buf.len()) };
        if n <= 0 || (n as usize) >= buf.len() {
            return None;
        }
        buf.truncate(n as usize);
        String::from_utf8(buf).ok()
    }

    fn mkdir(&mut self, path: &str) -> Result<(), Errno> {
        match std::fs::create_dir(path) {
            Err(e) if e.kind() != std::io::ErrorKind::AlreadyExists => Err(errno(e)),
            _ => Ok(()),
        }
    }
}

fn pick_target(args: &mut Vec<String>) -> Result<&'static Target<'static>, String> {
    let mut t: Option<String> = None;
    let mut i = 0;
    while i < args.len() && args[i] != "--" {
        let v = if args[i] == "--target" {
            if i + 1 == args.len() {
                return Err(String::from("--target needs a target name"));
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
    target::builtin(&v).ok_or_else(|| {
        let names: Vec<&str> = target::BUILTIN.iter().map(|t| t.name).collect();
        format!("unknown target `{v}` (built in: {})", names.join(", "))
    })
}

fn main() {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    let t = match pick_target(&mut args) {
        Ok(t) => t,
        Err(e) => {
            eprintln!("tinyrust: error: {e}");
            std::process::exit(driver::EXIT_USAGE);
        }
    };
    let arg_refs: Vec<&str> = args.iter().map(|s| s.as_str()).collect();
    let mut sys = LinuxSys { t0_us: mono_us() };
    let st = driver::run(&mut sys, t, &arg_refs);
    let _ = std::io::stdout().flush();
    std::process::exit(st);
}

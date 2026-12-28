//! Single-threaded Linux terminal session. Block the signals before entering
//! raw mode and consume them through the same wait as keyboard input.
use core::mem::MaybeUninit;
use core::ptr;
use core::time::Duration;

pub type Result<T> = core::result::Result<T, i32>;

#[cfg(not(all(
    target_os = "linux",
    any(target_arch = "x86_64", target_arch = "aarch64")
)))]
compile_error!("Terminal ABI currently supports Linux x86_64 and aarch64");

// Linux libc ABI on the targets above. No termios fields are accessed by Rust.
type Termios = [MaybeUninit<u32>; 15];
type SigSet = [u64; 16];
const SIGWINCH: i32 = 28;
const TIOCGWINSZ: usize = 0x5413;
const POLLIN: i16 = 1;

#[repr(C)]
struct PollFd {
    fd: i32,
    events: i16,
    revents: i16,
}

unsafe extern "C" {
    fn read(fd: i32, buf: *mut core::ffi::c_void, count: usize) -> isize;
    fn close(fd: i32) -> i32;
    fn tcgetattr(fd: i32, state: *mut Termios) -> i32;
    fn cfmakeraw(state: *mut Termios);
    fn tcsetattr(fd: i32, when: i32, state: *const Termios) -> i32;
    fn ioctl(fd: i32, request: usize, ...) -> i32;
    fn sigemptyset(set: *mut SigSet) -> i32;
    fn sigaddset(set: *mut SigSet, signal: i32) -> i32;
    fn sigprocmask(how: i32, set: *const SigSet, old: *mut SigSet) -> i32;
    fn signalfd(fd: i32, mask: *const SigSet, flags: i32) -> i32;
    fn ppoll(fds: *mut PollFd, count: usize, timeout: *const [i64; 2], mask: *const SigSet) -> i32;
}

fn check(result: i32) -> Result<i32> {
    if result < 0 {
        Err(unsafe { *libc::__errno_location() })
    } else {
        Ok(result)
    }
}

pub enum Event {
    Tick,
    Resize,
    Key,
    Quit,
}

pub struct Terminal {
    original: Termios,
    signals: i32,
}

impl Terminal {
    pub fn enter() -> Result<Self> {
        let mut original = [MaybeUninit::uninit(); 15];
        let mut mask = [0; 16];
        // SAFETY: these buffers match the native layouts. The mask stays
        // blocked until process exit; there are no worker threads or children.
        unsafe {
            check(tcgetattr(0, &mut original))?;
            check(sigemptyset(&mut mask))?;
            for sig in [1, 2, 3, 15, SIGWINCH] {
                // HUP, INT, QUIT, TERM, WINCH
                check(sigaddset(&mut mask, sig))?;
            }
            check(sigprocmask(0, &mask, ptr::null_mut()))?;
            let signals = check(signalfd(-1, &mask, 0))?;
            let mut raw = original;
            cfmakeraw(&mut raw);
            check(tcsetattr(0, 0, &raw))?;
            Ok(Self { original, signals })
        }
    }

    pub fn size(&self) -> Result<(u16, u16)> {
        let mut winsize = [0u16; 4];
        // SAFETY: winsize is four consecutive unsigned shorts.
        check(unsafe { ioctl(1, TIOCGWINSZ, winsize.as_mut_ptr()) })?;
        Ok(match winsize {
            [0, ..] | [_, 0, ..] => (80, 24),
            [rows, cols, ..] => (cols, rows),
        })
    }

    pub fn wait(&mut self, timeout: Option<Duration>) -> Result<Event> {
        let mut fds = [0, self.signals].map(|fd| PollFd {
            fd,
            events: POLLIN,
            revents: 0,
        });
        let time = timeout.map(|t| [t.as_secs() as i64, t.subsec_nanos() as i64]);
        // SAFETY: the two descriptors and optional timespec live through ppoll.
        let ready = unsafe {
            ppoll(
                fds.as_mut_ptr(),
                fds.len(),
                time.as_ref().map_or(ptr::null(), ptr::from_ref),
                ptr::null(),
            )
        };
        if check(ready)? == 0 {
            return Ok(Event::Tick);
        }
        if fds[1].revents & POLLIN != 0 {
            let mut info = [0u8; 128];
            let mut done = 0;
            while done < info.len() {
                let n = check(unsafe {
                    read(self.signals, info[done..].as_mut_ptr().cast(), info.len() - done)
                } as i32)? as usize;
                if n == 0 { return Err(0); }
                done += n;
            }
            let signal = i32::from_ne_bytes(info[..4].try_into().unwrap());
            return Ok(if signal == SIGWINCH {
                Event::Resize
            } else {
                Event::Quit
            });
        }
        if fds[0].revents & POLLIN == 0 {
            return Ok(Event::Quit);
        }
        let mut keys = [0u8; 64];
        // Read directly: stdin's buffered reader could hide bytes from ppoll.
        // SAFETY: read writes at most keys.len() bytes to the stack buffer.
        let n = check(unsafe { read(0, keys.as_mut_ptr().cast(), keys.len()) } as i32)? as usize;
        Ok(
            if n == 0 || keys[..n].iter().any(|&k| matches!(k, b'q' | 3)) {
                Event::Quit
            } else {
                Event::Key
            },
        )
    }
}

impl Drop for Terminal {
    fn drop(&mut self) {
        // SAFETY: original is the untouched state returned by tcgetattr.
        unsafe {
            tcsetattr(0, 0, &self.original);
        }
        crate::write_all(1, b"\x1b[0m\x1b[?25h\x1b[?1049l");
        unsafe { close(self.signals) };
    }
}

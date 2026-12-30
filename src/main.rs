#![cfg_attr(not(test), no_std)]
#![cfg_attr(not(test), no_main)]
#![cfg_attr(test, allow(dead_code))]

extern crate alloc;

#[cfg(all(not(test), not(windows)))]
#[link(name = "c")]
unsafe extern "C" {}

#[cfg(windows)]
unsafe extern "C" {
    // msvcrt aligned allocation; posix_memalign does not exist here.
    fn _aligned_malloc(size: usize, alignment: usize) -> *mut core::ffi::c_void;
    fn _aligned_free(ptr: *mut core::ffi::c_void);
    fn _errno() -> *mut i32;
}

fn errno() -> i32 {
    #[cfg(windows)]
    // SAFETY: _errno returns this thread's errno cell.
    unsafe {
        *_errno()
    }
    #[cfg(not(windows))]
    // SAFETY: __errno_location returns this thread's errno cell.
    unsafe {
        *libc::__errno_location()
    }
}

mod cli;
mod render;
mod terminal;
mod tree;

use alloc::{borrow::ToOwned, string::String, vec::Vec};
use cli::Options;
use core::time::Duration;
use render::{Anim, View};
use terminal::{Event, Terminal};

#[cfg(not(test))]
struct Malloc;

#[cfg(not(test))]
unsafe impl alloc::alloc::GlobalAlloc for Malloc {
    unsafe fn alloc(&self, layout: alloc::alloc::Layout) -> *mut u8 {
        if layout.align() > 16 {
            #[cfg(windows)]
            // SAFETY: alignment is a power of two above 16 here.
            return unsafe { _aligned_malloc(layout.size().max(1), layout.align()).cast() };
            #[cfg(not(windows))]
            {
                let mut ptr = core::ptr::null_mut();
                let rc = unsafe {
                    libc::posix_memalign(&mut ptr, layout.align(), layout.size().max(1))
                };
                return if rc == 0 { ptr.cast() } else { core::ptr::null_mut() };
            }
        }
        unsafe { libc::malloc(layout.size().max(1)).cast() }
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: alloc::alloc::Layout) {
        #[cfg(windows)]
        if layout.align() > 16 {
            // SAFETY: ptr came from _aligned_malloc in alloc above.
            unsafe { _aligned_free(ptr.cast()) }
            return;
        }
        let _ = layout;
        unsafe { libc::free(ptr.cast()) }
    }
    unsafe fn realloc(&self, ptr: *mut u8, layout: alloc::alloc::Layout, new_size: usize) -> *mut u8 {
        if layout.align() > 16 {
            let new = unsafe { self.alloc(alloc::alloc::Layout::from_size_align_unchecked(new_size.max(1), layout.align())) };
            if !new.is_null() {
                unsafe {
                    core::ptr::copy_nonoverlapping(ptr, new, layout.size().min(new_size));
                    self.dealloc(ptr, layout);
                }
            }
            return new;
        }
        unsafe { libc::realloc(ptr.cast(), new_size.max(1)).cast() }
    }
}

#[cfg(not(test))]
#[global_allocator]
static ALLOC: Malloc = Malloc;

#[cfg(not(test))]
#[unsafe(no_mangle)]
pub extern "C" fn rust_eh_personality() {}

/// Panics abort, so unwinding never resumes; the symbol only has to
/// exist for the debug link, where precompiled alloc references it.
#[cfg(all(not(test), not(windows)))]
#[unsafe(no_mangle)]
pub extern "C" fn _Unwind_Resume() -> ! {
    unsafe { libc::abort() }
}

#[cfg(not(test))]
#[panic_handler]
fn panic(_info: &core::panic::PanicInfo) -> ! {
    unsafe { libc::abort() }
}

pub fn write_all(fd: i32, mut bytes: &[u8]) {
    while !bytes.is_empty() {
        // Count/return types differ: size_t/isize on Linux, c_uint/c_int
        // in the Windows libc bindings.
        let n = unsafe { libc::write(fd, bytes.as_ptr().cast(), bytes.len() as _) } as isize;
        if n < 0 && errno() == libc::EINTR {
            continue;
        }
        if n <= 0 { return; }
        bytes = &bytes[n as usize..];
    }
}

fn read_fd(fd: i32, buf: &mut [u8]) -> isize {
    unsafe { libc::read(fd, buf.as_mut_ptr().cast(), buf.len() as _) as isize }
}

/// No CRLF translation for the save file on Windows.
#[cfg(windows)]
const O_BINARY: i32 = libc::O_BINARY;
#[cfg(not(windows))]
const O_BINARY: i32 = 0;

/// Absolute path from an environment variable, or None. Relative
/// values are ignored, so without HOME nothing falls back to the
/// current directory.
fn env_path(var: &str, suffix: &str) -> Option<String> {
    let name = alloc::ffi::CString::new(var).unwrap();
    let value = unsafe { libc::getenv(name.as_ptr()) };
    if value.is_null() {
        return None;
    }
    let value = unsafe { core::ffi::CStr::from_ptr(value) }.to_string_lossy();
    let absolute = value.starts_with('/')
        || value.starts_with("\\\\")
        || (value.len() > 2
            && value.as_bytes()[1] == b':'
            && matches!(value.as_bytes()[2], b'/' | b'\\'));
    if !absolute {
        return None;
    }
    let mut path = value.into_owned();
    path.push_str(suffix);
    Some(path)
}

fn default_cache_path() -> Option<String> {
    #[cfg(windows)]
    let places = [("LOCALAPPDATA", "/cbonsai"), ("HOME", "/.cache/cbonsai")];
    #[cfg(not(windows))]
    let places = [("XDG_CACHE_HOME", "/cbonsai"), ("HOME", "/.cache/cbonsai")];
    places.iter().find_map(|(var, suffix)| env_path(var, suffix))
}

enum ReadError {
    Missing,
    Failed,
}

fn read_bytes(path: &str) -> Result<Vec<u8>, ReadError> {
    let name = alloc::ffi::CString::new(path).map_err(|_| ReadError::Failed)?;
    let fd = unsafe { libc::open(name.as_ptr(), libc::O_RDONLY | O_BINARY) };
    if fd < 0 {
        return Err(if errno() == libc::ENOENT {
            ReadError::Missing
        } else {
            ReadError::Failed
        });
    }
    let mut out = Vec::new();
    let mut buf = [0u8; 4096];
    loop {
        let n = read_fd(fd, &mut buf);
        if n < 0 {
            if errno() == libc::EINTR {
                continue;
            }
            unsafe { libc::close(fd) };
            return Err(ReadError::Failed);
        }
        if n == 0 {
            break;
        }
        out.extend_from_slice(&buf[..n as usize]);
    }
    unsafe { libc::close(fd) };
    Ok(out)
}

fn read_file(path: &str) -> Option<String> {
    read_bytes(path)
        .ok()
        .map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
}

fn config_candidates() -> Vec<String> {
    #[cfg(windows)]
    let places = [("APPDATA", "\\omni-bonsai\\config")];
    #[cfg(not(windows))]
    let places = [
        ("XDG_CONFIG_HOME", "/omni-bonsai/config"),
        ("HOME", "/.config/omni-bonsai/config"),
    ];
    places
        .iter()
        .filter_map(|(var, suffix)| env_path(var, suffix))
        .collect()
}

/// Explicit --config must read; the default paths are optional and
/// tried in order until one exists. Returns the source name with the
/// text so config errors can name the file.
fn config_text(scan: &cli::Scan) -> Result<Option<(String, String)>, String> {
    let read_config = |path: &str| -> Result<Option<(String, String)>, String> {
        match read_bytes(path) {
            Ok(bytes) => String::from_utf8(bytes)
                .map(|text| Some((path.to_owned(), text)))
                .map_err(|_| {
                    let mut msg = String::from("config is not valid UTF-8: ");
                    msg.push_str(path);
                    msg
                }),
            Err(ReadError::Missing) => Ok(None),
            Err(ReadError::Failed) => {
                let mut msg = String::from("cannot read config: ");
                msg.push_str(path);
                Err(msg)
            }
        }
    };
    match scan {
        cli::Scan::Explicit(path) => match read_config(path)? {
            Some(found) => Ok(Some(found)),
            None => {
                let mut msg = String::from("cannot read config: ");
                msg.push_str(path);
                Err(msg)
            }
        },
        cli::Scan::Default => {
            for path in config_candidates() {
                if let Some(found) = read_config(&path)? {
                    return Ok(Some(found));
                }
            }
            Ok(None)
        }
        cli::Scan::Meta | cli::Scan::SkipConfig => Ok(None),
    }
}

/// False when saving was asked for and failed; the caller turns
/// that into a nonzero exit code.
fn save_progress(opts: &Options, seed: u64, progress: usize) -> bool {
    let Some(file) = &opts.save else { return true };
    let Some(path) = file.clone().or_else(default_cache_path) else {
        error_line("error: no cache path; set HOME or pass --save=FILE");
        return false;
    };
    if file.is_none() {
        // The default cache directory may not exist yet.
        if let Some(parent) = path.rsplit_once('/').map(|(dir, _)| dir) {
            let mut dir = String::new();
            for part in parent.split('/') {
                if part.is_empty() {
                    continue;
                }
                dir.push('/');
                dir.push_str(part);
                if let Ok(name) = alloc::ffi::CString::new(dir.as_str()) {
                    #[cfg(windows)]
                    unsafe {
                        libc::mkdir(name.as_ptr())
                    };
                    #[cfg(not(windows))]
                    unsafe {
                        libc::mkdir(name.as_ptr(), 0o755)
                    };
                }
            }
        }
    }
    let mut text = String::new();
    render::push_uint(&mut text, seed);
    text.push(' ');
    render::push_int(&mut text, progress as i64);
    let written = alloc::ffi::CString::new(path.as_str()).ok().and_then(|name| {
        let fd = unsafe {
            libc::open(name.as_ptr(), libc::O_WRONLY | libc::O_CREAT | libc::O_TRUNC | O_BINARY, 0o644)
        };
        if fd < 0 {
            return None;
        }
        write_all(fd, text.as_bytes());
        unsafe { libc::close(fd) };
        Some(())
    });
    if written.is_none() {
        let mut msg = String::from("error: file was not opened properly for writing: ");
        msg.push_str(&path);
        error_line(&msg);
        return false;
    }
    true
}

/// -T: slurp stdin, then reopen the tty so keys still work.
fn read_stdin_text(opts: &mut Options) -> bool {
    let Some((row, col)) = opts.text_origin else { return true };
    let mut bytes = Vec::new();
    let mut buf = [0u8; 4096];
    loop {
        let n = read_fd(0, &mut buf);
        if n < 0 {
            if errno() == libc::EINTR {
                continue;
            }
            error_line("error: Failed reading text from stdin!");
            return false;
        }
        if n == 0 {
            break;
        }
        bytes.extend_from_slice(&buf[..n as usize]);
    }
    opts.style.text = Some((row, col, String::from_utf8_lossy(&bytes).into_owned()));
    if unsafe { libc::isatty(1) } == 1 {
        #[cfg(windows)]
        let tty_path = c"CONIN$";
        #[cfg(not(windows))]
        let tty_path = c"/dev/tty";
        let tty = unsafe { libc::open(tty_path.as_ptr(), libc::O_RDONLY) };
        if tty >= 0 {
            unsafe {
                libc::dup2(tty, 0);
                libc::close(tty);
            }
        }
    }
    true
}

/// Ok(true) is a clean run, Ok(false) a reported failure such as a
/// load or save error, Err a terminal error.
fn run(mut opts: Options) -> terminal::Result<bool> {
    if !read_stdin_text(&mut opts) {
        return Ok(false);
    }
    let mut success = true;
    let mut target = 0usize;
    let mut seed = opts.seed.unwrap_or_else(terminal::realtime_nanos);
    if let Some(file) = &opts.load {
        let path = file.clone().or_else(default_cache_path);
        let loaded = path.as_deref().and_then(|path| {
            read_file(path).and_then(|text| {
                let mut parts = text.split_whitespace();
                let seed: u64 = parts.next()?.parse().ok()?;
                let count: usize = parts.next()?.parse().ok()?;
                Some((seed, count))
            })
        });
        match loaded {
            Some((loaded_seed, count)) => {
                // An explicit seed wins over the loaded one; the
                // loaded progress still applies.
                if opts.seed.is_none() {
                    seed = loaded_seed;
                }
                target = count;
            }
            None => {
                // The screensaver bundle loads the default file when
                // it exists; a missing one is a fresh start, not an
                // error. An explicit load that fails is an error.
                let missing_default = !opts.explicit_load
                    && path
                        .as_deref()
                        .is_some_and(|p| matches!(read_bytes(p), Err(ReadError::Missing)));
                if !missing_default {
                    match &path {
                        Some(path) => {
                            let mut msg = String::from(
                                "error: file was not opened properly for reading: ",
                            );
                            msg.push_str(path);
                            error_line(&msg);
                        }
                        None => error_line(
                            "error: no cache path; set HOME or pass --load=FILE",
                        ),
                    }
                    if opts.explicit_load {
                        return Ok(false);
                    }
                    success = false;
                }
            }
        }
    }
    let mut trace = Vec::with_capacity(256);
    let mut frame = String::with_capacity(8192);
    let tty = unsafe { libc::isatty(0) } == 1 && unsafe { libc::isatty(1) } == 1;
    if !tty {
        let _prep = terminal::prepare_stdout();
        tree::grow(seed, opts.multiplier, opts.life, opts.shape, &mut trace);
        // --print is the finished tree, still, in a pipe and in a
        // terminal alike. Without it a pipe gets one animation frame.
        let anim = (!opts.print && (opts.wind || opts.falling)).then_some(Anim {
            frame: 30,
            seed,
            wind: opts.wind,
            falling: opts.falling,
        });
        View::redraw(&mut frame, &opts.style, (80, 24), &trace, trace.len(), anim);
        frame.push_str("\x1b[0m\x1b[24;1H\n");
        write_all(1, frame.as_bytes());
        return Ok(save_progress(&opts, seed, trace.len()) && success);
    }
    let mut tty = Terminal::enter()?;
    let mut size;
    frame.push_str("\x1b[?1049h\x1b[?25l");
    let animate = opts.wind || opts.falling;
    // Animation frames come from the clock, not from growth ticks,
    // so a fast or slow -t does not speed up or stall the leaves.
    let anim_epoch = terminal::monotonic_nanos();
    let anim_frame = |epoch: u64| {
        terminal::monotonic_nanos().saturating_sub(epoch) / 80_000_000
    };
    let mut last_frame = 0u64;
    let mut progress;
    'trees: loop {
        tree::grow(seed, opts.multiplier, opts.life, opts.shape, &mut trace);
        // Loaded progress is shown instantly, live growth resumes after it.
        let mut shown = if opts.live {
            target.min(trace.len()).max(1.min(trace.len()))
        } else {
            trace.len()
        };
        target = 0;
        progress = shown;
        size = tty.size()?;
        let anim = animate.then_some(Anim {
            frame: anim_frame(anim_epoch),
            seed,
            wind: opts.wind,
            falling: opts.falling,
        });
        let mut view = View::redraw(&mut frame, &opts.style, size, &trace, shown, anim);
        let mut since = terminal::monotonic_nanos();
        loop {
            if !frame.is_empty() {
                write_all(1, frame.as_bytes());
                frame.clear();
            }
            let growing = shown < trace.len();
            if !growing && opts.print && !opts.infinite {
                break 'trees;
            }
            let delay = if growing {
                Some(opts.step)
            } else if opts.infinite {
                Some(opts.wait)
            } else {
                animate.then_some(Duration::from_millis(80))
            };
            let timeout = delay.map(|d| {
                let elapsed = Duration::from_nanos(terminal::monotonic_nanos().saturating_sub(since));
                let left = d.saturating_sub(elapsed);
                if animate {
                    left.min(Duration::from_millis(80))
                } else {
                    left
                }
            });
            match tty.wait(timeout)? {
                Event::Quit => break 'trees,
                Event::Suspend => {
                    tty.suspend();
                    size = tty.size()?;
                    let anim = animate.then_some(Anim {
                        frame: anim_frame(anim_epoch),
                        seed,
                        wind: opts.wind,
                        falling: opts.falling,
                    });
                    view = View::redraw(&mut frame, &opts.style, size, &trace, shown, anim);
                    since = terminal::monotonic_nanos();
                }
                Event::Key if opts.screensaver => break 'trees,
                Event::Key if !growing && !opts.infinite => break 'trees,
                Event::Key if !growing => break,
                Event::Key => continue,
                Event::Resize => {
                    size = tty.size()?;
                    let anim = animate.then_some(Anim {
                        frame: anim_frame(anim_epoch),
                        seed,
                        wind: opts.wind,
                        falling: opts.falling,
                    });
                    view = View::redraw(&mut frame, &opts.style, size, &trace, shown, anim);
                    if !growing { since = terminal::monotonic_nanos(); }
                }
                Event::Tick if animate => {
                    let elapsed = Duration::from_nanos(
                        terminal::monotonic_nanos().saturating_sub(since),
                    );
                    if growing {
                        if elapsed >= opts.step {
                            let steps = (elapsed.as_nanos() / opts.step.as_nanos().max(1))
                                .max(1) as usize;
                            shown = (shown + steps).min(trace.len());
                            progress = shown;
                            since = terminal::monotonic_nanos();
                        }
                    } else if opts.infinite && elapsed >= opts.wait {
                        break;
                    } else if !opts.infinite {
                        // Animation ticks pace themselves.
                        since = terminal::monotonic_nanos();
                    }
                    // About 12 frames a second, each one only the
                    // cells that changed since the previous frame.
                    let now = terminal::monotonic_nanos();
                    if now.saturating_sub(last_frame) >= 80_000_000 || shown >= trace.len() {
                        last_frame = now;
                        let anim = Some(Anim {
                            frame: anim_frame(anim_epoch),
                            seed,
                            wind: opts.wind,
                            falling: opts.falling,
                        });
                        view.redraw_diff(&mut frame, &trace, shown, anim);
                    }
                }
                Event::Tick if growing => {
                    view.step(&mut frame, &trace[shown]);
                    shown += 1;
                    if opts.style.verbose > 0 {
                        render::verbose_overlay(
                            &mut frame,
                            i32::from(size.0),
                            i32::from(size.1),
                            shown,
                            trace.len(),
                        );
                    }
                    progress = shown;
                    since = terminal::monotonic_nanos();
                }
                Event::Tick => break,
            }
        }
        seed = seed.wrapping_add(1);
    }
    // Leave the alternate screen first so a save error is visible.
    drop(tty);
    success = save_progress(&opts, seed, progress) && success;
    if opts.print && !opts.infinite && progress >= trace.len() {
        frame.clear();
        View::redraw(&mut frame, &opts.style, size, &trace, trace.len(), None);
        frame.push_str("\x1b[0m\n");
        write_all(1, frame.as_bytes());
    }
    Ok(success)
}

fn error_line(error: &str) {
    write_all(2, b"omni-bonsai: ");
    write_all(2, error.as_bytes());
    write_all(2, b"\n");
}

#[cfg(not(test))]
#[unsafe(no_mangle)]
pub extern "C" fn main(argc: i32, argv: *const *const core::ffi::c_char) -> i32 {
    let args: Vec<String> = (1..argc)
        .map(|i| {
            let ptr = unsafe { *argv.add(i as usize) };
            let bytes = unsafe { core::ffi::CStr::from_ptr(ptr) }.to_bytes();
            String::from_utf8_lossy(bytes).into_owned()
        })
        .collect();
    // Help and version work even with a broken config file. The scan
    // knows which arguments are values, so --message --help is a
    // message and -lh is help.
    let scan = cli::scan(&args);
    let config = config_text(&scan);
    let parsed = config.and_then(|found| {
        Options::parse(
            args.into_iter(),
            found.as_ref().map(|(source, text)| (source.as_str(), text.as_str())),
        )
    });
    match parsed {
        Ok(None) => 0,
        Ok(Some(opts)) => match run(opts) {
            Ok(true) => 0,
            Ok(false) => 1,
            Err(errno) => {
                #[cfg(windows)]
                {
                    // Terminal errors are Win32 codes, not CRT errno.
                    let mut msg = String::from("terminal error ");
                    render::push_int(&mut msg, i64::from(errno));
                    error_line(&msg);
                }
                #[cfg(not(windows))]
                {
                    let msg = unsafe { core::ffi::CStr::from_ptr(libc::strerror(errno)) };
                    error_line(&String::from_utf8_lossy(msg.to_bytes()));
                }
                1
            }
        },
        Err(error) => {
            error_line(&error);
            write_all(2, b"Try --help for usage.\n");
            2
        }
    }
}

#[cfg(test)]
fn main() {}

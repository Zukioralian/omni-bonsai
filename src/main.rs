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
use render::View;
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

fn default_cache_path() -> String {
    #[cfg(windows)]
    let places = [("LOCALAPPDATA", "/cbonsai"), ("HOME", "/.cache/cbonsai")];
    #[cfg(not(windows))]
    let places = [("XDG_CACHE_HOME", "/cbonsai"), ("HOME", "/.cache/cbonsai")];
    for (var, suffix) in places {
        let name = alloc::ffi::CString::new(var).unwrap();
        let value = unsafe { libc::getenv(name.as_ptr()) };
        if !value.is_null() {
            let value = unsafe { core::ffi::CStr::from_ptr(value) }.to_string_lossy();
            if !value.is_empty() {
                let mut path = value.into_owned();
                path.push_str(suffix);
                return path;
            }
        }
    }
    "cbonsai".to_owned()
}

fn read_file(path: &str) -> Option<String> {
    let name = alloc::ffi::CString::new(path).ok()?;
    let fd = unsafe { libc::open(name.as_ptr(), libc::O_RDONLY | O_BINARY) };
    if fd < 0 {
        return None;
    }
    let mut out = Vec::new();
    let mut buf = [0u8; 4096];
    loop {
        let n = read_fd(fd, &mut buf);
        if n < 0 {
            unsafe { libc::close(fd) };
            return None;
        }
        if n == 0 {
            break;
        }
        out.extend_from_slice(&buf[..n as usize]);
    }
    unsafe { libc::close(fd) };
    Some(String::from_utf8_lossy(&out).into_owned())
}

fn save_progress(opts: &Options, seed: u64, progress: usize) {
    let Some(file) = &opts.save else { return };
    let path = file.clone().unwrap_or_else(default_cache_path);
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
    }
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

fn run(mut opts: Options) -> terminal::Result<()> {
    if !read_stdin_text(&mut opts) {
        return Ok(());
    }
    let mut target = 0usize;
    let mut seed = opts.seed.unwrap_or_else(|| terminal::realtime_nanos());
    if let Some(file) = &opts.load {
        let path = file.clone().unwrap_or_else(default_cache_path);
        match read_file(&path).and_then(|text| {
            let mut parts = text.split_whitespace();
            let seed: u64 = parts.next()?.parse().ok()?;
            let count: usize = parts.next()?.parse().ok()?;
            Some((seed, count))
        }) {
            Some((loaded_seed, count)) => {
                seed = loaded_seed;
                target = count;
            }
            None => {
                let mut msg = String::from("error: file was not opened properly for reading: ");
                msg.push_str(&path);
                error_line(&msg);
            }
        }
    }
    let mut trace = Vec::with_capacity(256);
    let mut frame = String::with_capacity(8192);
    let tty = unsafe { libc::isatty(0) } == 1 && unsafe { libc::isatty(1) } == 1;
    if !tty {
        let _prep = terminal::prepare_stdout();
        tree::grow(seed, opts.multiplier, opts.life, &mut trace);
        View::redraw(&mut frame, &opts.style, (80, 24), &trace, trace.len());
        frame.push_str("\x1b[0m\x1b[24;1H\n");
        write_all(1, frame.as_bytes());
        save_progress(&opts, seed, trace.len());
        return Ok(());
    }
    let mut tty = Terminal::enter()?;
    let mut size = tty.size()?;
    frame.push_str("\x1b[?1049h\x1b[?25l");
    let mut progress;
    'trees: loop {
        tree::grow(seed, opts.multiplier, opts.life, &mut trace);
        // Loaded progress is shown instantly, live growth resumes after it.
        let mut shown = if opts.live {
            target.min(trace.len()).max(1.min(trace.len()))
        } else {
            trace.len()
        };
        target = 0;
        progress = shown;
        size = tty.size()?;
        let mut view = View::redraw(&mut frame, &opts.style, size, &trace, shown);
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
            let delay = if growing { Some(opts.step) } else { opts.infinite.then_some(opts.wait) };
            let timeout = delay.map(|d| {
                let elapsed = Duration::from_nanos(terminal::monotonic_nanos().saturating_sub(since));
                d.saturating_sub(elapsed)
            });
            match tty.wait(timeout)? {
                Event::Quit => break 'trees,
                Event::Key if opts.screensaver => break 'trees,
                Event::Key if !growing && !opts.infinite => break 'trees,
                Event::Key if !growing => break,
                Event::Key => continue,
                Event::Resize => {
                    size = tty.size()?;
                    view = View::redraw(&mut frame, &opts.style, size, &trace, shown);
                    if !growing { since = terminal::monotonic_nanos(); }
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
    save_progress(&opts, seed, progress);
    if opts.print && !opts.infinite && progress >= trace.len() {
        frame.clear();
        View::redraw(&mut frame, &opts.style, size, &trace, trace.len());
        frame.push_str("\x1b[0m\n");
        write_all(1, frame.as_bytes());
    }
    Ok(())
}

fn error_line(error: &str) {
    write_all(2, b"omni-bonsai: ");
    write_all(2, error.as_bytes());
    write_all(2, b"\n");
}

#[cfg(not(test))]
#[unsafe(no_mangle)]
pub extern "C" fn main(argc: i32, argv: *const *const core::ffi::c_char) -> i32 {
    let args = (1..argc).map(|i| {
        let ptr = unsafe { *argv.add(i as usize) };
        let bytes = unsafe { core::ffi::CStr::from_ptr(ptr) }.to_bytes();
        String::from_utf8_lossy(bytes).into_owned()
    });
    match Options::parse(args) {
        Ok(None) => 0,
        Ok(Some(opts)) => match run(opts) {
            Ok(()) => 0,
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

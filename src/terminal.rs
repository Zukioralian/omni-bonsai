//! Single-threaded terminal session: Linux signals through signalfd, or
//! Win32 console records, consumed through the same wait as keyboard input.

#[cfg(not(any(
    windows,
    all(target_os = "linux", any(target_arch = "x86_64", target_arch = "aarch64"))
)))]
compile_error!("Terminal ABI currently supports Linux x86_64/aarch64 and Windows");

#[cfg(all(target_os = "linux", any(target_arch = "x86_64", target_arch = "aarch64")))]
mod imp {
    use core::mem::MaybeUninit;
    use core::ptr;
    use core::time::Duration;

    pub type Result<T> = core::result::Result<T, i32>;


    // Linux libc ABI on the targets above. No termios fields are accessed by Rust.
    type Termios = [MaybeUninit<u32>; 15];
    type SigSet = [u64; 16];
    const SIGWINCH: i32 = 28;
    const SIGTSTP: i32 = 20;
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
        Suspend,
    }

    pub struct Terminal {
        original: Termios,
        raw: Termios,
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
                for sig in [1, 2, 3, 15, SIGWINCH, SIGTSTP] {
                    // HUP, INT, QUIT, TERM, WINCH, TSTP
                    check(sigaddset(&mut mask, sig))?;
                }
                check(sigprocmask(0, &mask, ptr::null_mut()))?;
                let signals = check(signalfd(-1, &mask, 0))?;
                let mut raw = original;
                cfmakeraw(&mut raw);
                check(tcsetattr(0, 0, &raw))?;
                Ok(Self { original, raw, signals })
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
                return Ok(match signal {
                    SIGWINCH => Event::Resize,
                    SIGTSTP => Event::Suspend,
                    _ => Event::Quit,
                });
            }
            if fds[0].revents & POLLIN == 0 {
                return Ok(Event::Quit);
            }
            let mut keys = [0u8; 64];
            // Read directly: stdin's buffered reader could hide bytes from ppoll.
            // SAFETY: read writes at most keys.len() bytes to the stack buffer.
            let n = check(unsafe { read(0, keys.as_mut_ptr().cast(), keys.len()) } as i32)? as usize;
            if n == 0 {
                return Ok(Event::Quit);
            }
            // Raw mode turns Ctrl+C and Ctrl+Z into bytes 3 and 26.
            for &key in &keys[..n] {
                match key {
                    b'q' | 3 => return Ok(Event::Quit),
                    26 => return Ok(Event::Suspend),
                    _ => {}
                }
            }
            Ok(Event::Key)
        }
    }

    impl Terminal {
        /// Ctrl+Z or an outside SIGTSTP: hand the terminal back,
        /// stop, and take it again on fg. Returns after resume; the
        /// caller redraws.
        pub fn suspend(&mut self) {
            crate::write_all(1, b"\x1b[0m\x1b[?25h\x1b[?1049l");
            let mut mask = [0u64; 16];
            // SAFETY: mask is a native sigset_t; original and raw
            // came from tcgetattr in enter().
            unsafe {
                tcsetattr(0, 0, &self.original);
                sigemptyset(&mut mask);
                sigaddset(&mut mask, SIGTSTP);
                // SIG_UNBLOCK, stop with the default disposition,
                // then block it again for signalfd. SIGCONT wakes
                // the process on fg whatever the mask says.
                sigprocmask(1, &mask, ptr::null_mut());
                // An inherited SIG_IGN would swallow the stop.
                libc::signal(SIGTSTP, libc::SIG_DFL);
                libc::raise(SIGTSTP);
                sigprocmask(0, &mask, ptr::null_mut());
                tcsetattr(0, 0, &self.raw);
            }
            crate::write_all(1, b"\x1b[?1049h\x1b[?25l");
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

    pub fn monotonic_nanos() -> u64 {
        now_ns(libc::CLOCK_MONOTONIC)
    }
    pub fn realtime_nanos() -> u64 {
        now_ns(libc::CLOCK_REALTIME)
    }
    fn now_ns(clock: libc::clockid_t) -> u64 {
        let mut ts = libc::timespec { tv_sec: 0, tv_nsec: 0 };
        // SAFETY: ts is a writable timespec; clock is a valid clock id.
        unsafe { libc::clock_gettime(clock, &mut ts) };
        (ts.tv_sec as u64)
            .wrapping_mul(1_000_000_000)
            .wrapping_add(ts.tv_nsec as u64)
    }
    /// Linux terminals already speak ANSI/UTF-8; nothing to prepare.
    pub struct StdoutPrep;
    pub fn prepare_stdout() -> StdoutPrep {
        StdoutPrep
    }
}

#[cfg(windows)]
mod imp {
    //! Win32 console backend. Virtual-terminal processing renders the same
    //! ANSI stream as Linux; input and resize arrive as console records.
    use core::ffi::c_void;
    use core::ptr;
    use core::sync::atomic::{AtomicBool, Ordering};
    use core::time::Duration;

    pub type Result<T> = core::result::Result<T, i32>;

    type Handle = *mut c_void;
    const STD_INPUT_HANDLE: i32 = -10;
    const STD_OUTPUT_HANDLE: i32 = -11;
    const INVALID_HANDLE_VALUE: Handle = -1isize as Handle;
    const WAIT_OBJECT_0: u32 = 0;
    const WAIT_TIMEOUT: u32 = 0x102;
    const CP_UTF8: u32 = 65001;
    const KEY_EVENT: u16 = 0x0001;
    const WINDOW_BUFFER_SIZE_EVENT: u16 = 0x0004;
    const GENERIC_READ: u32 = 0x8000_0000;
    const GENERIC_WRITE: u32 = 0x4000_0000;
    const FILE_SHARE_READ: u32 = 0x0000_0001;
    const FILE_SHARE_WRITE: u32 = 0x0000_0002;
    const OPEN_EXISTING: u32 = 3;
    // Input modes.
    const ENABLE_PROCESSED_INPUT: u32 = 0x0001;
    const ENABLE_LINE_INPUT: u32 = 0x0002;
    const ENABLE_ECHO_INPUT: u32 = 0x0004;
    const ENABLE_WINDOW_INPUT: u32 = 0x0008;
    const ENABLE_MOUSE_INPUT: u32 = 0x0010;
    const ENABLE_QUICK_EDIT_MODE: u32 = 0x0040;
    const ENABLE_EXTENDED_FLAGS: u32 = 0x0080;
    // Output modes.
    const ENABLE_PROCESSED_OUTPUT: u32 = 0x0001;
    const ENABLE_VIRTUAL_TERMINAL_PROCESSING: u32 = 0x0004;

    #[repr(C)]
    #[derive(Clone, Copy, Default)]
    struct Coord {
        x: i16,
        y: i16,
    }
    #[repr(C)]
    #[derive(Clone, Copy, Default)]
    struct SmallRect {
        left: i16,
        top: i16,
        right: i16,
        bottom: i16,
    }
    #[repr(C)]
    #[derive(Default)]
    struct ConsoleScreenBufferInfo {
        size: Coord,
        cursor: Coord,
        attributes: u16,
        window: SmallRect,
        max_window: Coord,
    }
    #[repr(C)]
    #[derive(Clone, Copy)]
    struct KeyEventRecord {
        key_down: i32,
        repeat_count: u16,
        virtual_key_code: u16,
        virtual_scan_code: u16,
        unicode_char: u16,
        control_key_state: u32,
    }
    #[repr(C)]
    union EventRecord {
        key: KeyEventRecord,
        window_size: Coord,
        raw: [u32; 4],
    }
    #[repr(C)]
    struct InputRecord {
        event_type: u16,
        event: EventRecord,
    }
    #[repr(C)]
    #[derive(Default)]
    struct FileTime {
        low: u32,
        high: u32,
    }

    unsafe extern "system" {
        fn GetStdHandle(which: i32) -> Handle;
        fn CreateFileW(
            name: *const u16,
            access: u32,
            share: u32,
            security: *mut c_void,
            creation: u32,
            flags: u32,
            template: Handle,
        ) -> Handle;
        fn CloseHandle(handle: Handle) -> i32;
        fn GetConsoleMode(handle: Handle, mode: *mut u32) -> i32;
        fn SetConsoleMode(handle: Handle, mode: u32) -> i32;
        fn GetConsoleOutputCP() -> u32;
        fn SetConsoleOutputCP(code_page: u32) -> i32;
        fn GetConsoleScreenBufferInfo(
            handle: Handle,
            info: *mut ConsoleScreenBufferInfo,
        ) -> i32;
        fn ReadConsoleInputW(
            handle: Handle,
            records: *mut InputRecord,
            count: u32,
            read: *mut u32,
        ) -> i32;
        fn WaitForSingleObject(handle: Handle, milliseconds: u32) -> u32;
        fn QueryPerformanceCounter(count: *mut i64) -> i32;
        fn QueryPerformanceFrequency(frequency: *mut i64) -> i32;
        fn GetSystemTimeAsFileTime(time: *mut FileTime);
        fn SetConsoleCtrlHandler(
            handler: Option<extern "system" fn(u32) -> i32>,
            add: i32,
        ) -> i32;
        fn GetLastError() -> u32;
    }

    fn check(ok: i32) -> Result<()> {
        if ok == 0 {
            // SAFETY: reads this thread's last-error code.
            Err(unsafe { GetLastError() } as i32)
        } else {
            Ok(())
        }
    }
    fn valid(handle: Handle) -> bool {
        !handle.is_null() && handle != INVALID_HANDLE_VALUE
    }
    fn console_mode(handle: Handle) -> Option<u32> {
        let mut mode = 0u32;
        // SAFETY: mode is a writable DWORD.
        (valid(handle) && unsafe { GetConsoleMode(handle, &mut mode) } != 0).then_some(mode)
    }

    pub fn monotonic_nanos() -> u64 {
        let (mut count, mut frequency) = (0i64, 0i64);
        // SAFETY: both out-parameters are writable; QPC always succeeds
        // on supported Windows versions.
        unsafe {
            QueryPerformanceCounter(&mut count);
            QueryPerformanceFrequency(&mut frequency);
        }
        if frequency <= 0 {
            return 0;
        }
        ((count.max(0) as u128) * 1_000_000_000 / frequency as u128) as u64
    }
    pub fn realtime_nanos() -> u64 {
        let mut time = FileTime::default();
        // SAFETY: time is a writable FILETIME.
        unsafe { GetSystemTimeAsFileTime(&mut time) };
        // 100 ns ticks since 1601; only used as a seed.
        ((((time.high as u64) << 32) | time.low as u64) as u128 * 100) as u64
    }

    /// The non-tty print path still writes ANSI and UTF-8 glyphs; make a
    /// real console understand both, restoring mode and code page on
    /// drop. No-op when stdout is redirected.
    pub struct StdoutPrep(Option<(Handle, u32, u32)>);
    pub fn prepare_stdout() -> StdoutPrep {
        // SAFETY: standard handle lookup has no preconditions.
        let output = unsafe { GetStdHandle(STD_OUTPUT_HANDLE) };
        match console_mode(output) {
            Some(mode) => {
                // SAFETY: mode came from this console; CP_UTF8 is valid.
                let cp = unsafe {
                    SetConsoleMode(
                        output,
                        mode | ENABLE_PROCESSED_OUTPUT
                            | ENABLE_VIRTUAL_TERMINAL_PROCESSING,
                    );
                    let cp = GetConsoleOutputCP();
                    SetConsoleOutputCP(CP_UTF8);
                    cp
                };
                StdoutPrep(Some((output, mode, cp)))
            }
            None => StdoutPrep(None),
        }
    }
    impl Drop for StdoutPrep {
        fn drop(&mut self) {
            if let Some((output, mode, cp)) = self.0 {
                // SAFETY: saved values came from this console above.
                unsafe {
                    SetConsoleMode(output, mode);
                    SetConsoleOutputCP(cp);
                }
            }
        }
    }

    pub enum Event {
        Tick,
        Resize,
        Key,
        Quit,
        #[allow(dead_code)]
        Suspend,
    }

    static STOP: AtomicBool = AtomicBool::new(false);
    extern "system" fn stop(_event: u32) -> i32 {
        // Close/logoff/shutdown: let the main loop restore the terminal
        // instead of dying with the alternate screen still up.
        STOP.store(true, Ordering::Relaxed);
        1
    }

    pub struct Terminal {
        input: Handle,
        own_input: bool,
        output: Handle,
        input_mode: u32,
        output_mode: u32,
        output_cp: u32,
    }

    impl Terminal {
        pub fn enter() -> Result<Self> {
            // SAFETY: standard handle lookups have no preconditions.
            let (mut input, output) = unsafe {
                (
                    GetStdHandle(STD_INPUT_HANDLE),
                    GetStdHandle(STD_OUTPUT_HANDLE),
                )
            };
            let mut own_input = false;
            if console_mode(input).is_none() {
                // stdin was a pipe (-T text): reopen the console, the
                // CONIN$ twin of /dev/tty.
                let name: [u16; 7] = [b'C' as u16, b'O' as u16, b'N' as u16, b'I' as u16,
                    b'N' as u16, b'$' as u16, 0];
                // SAFETY: name is NUL-terminated UTF-16; no template.
                input = unsafe {
                    CreateFileW(
                        name.as_ptr(),
                        GENERIC_READ | GENERIC_WRITE,
                        FILE_SHARE_READ | FILE_SHARE_WRITE,
                        ptr::null_mut(),
                        OPEN_EXISTING,
                        0,
                        ptr::null_mut(),
                    )
                };
                own_input = valid(input);
            }
            let (Some(input_mode), Some(output_mode)) =
                (console_mode(input), console_mode(output))
            else {
                if own_input {
                    // SAFETY: handle came from CreateFileW above.
                    unsafe { CloseHandle(input) };
                }
                return Err(6); // ENXIO-ish
            };
            // SAFETY: static handler only sets a lock-free atomic.
            check(unsafe { SetConsoleCtrlHandler(Some(stop), 1) })?;
            let guard = Self {
                input,
                own_input,
                output,
                input_mode,
                output_mode,
                // SAFETY: no arguments, returns the current code page.
                output_cp: unsafe { GetConsoleOutputCP() },
            };
            // Raw keys: no echo, line editing or Ctrl+C signal (it
            // arrives as byte 3); window events report resizes.
            // EXTENDED_FLAGS makes the quick-edit change take effect, so
            // selecting text cannot pause growth.
            let raw_input = (input_mode
                & !(ENABLE_PROCESSED_INPUT
                    | ENABLE_LINE_INPUT
                    | ENABLE_ECHO_INPUT
                    | ENABLE_MOUSE_INPUT
                    | ENABLE_QUICK_EDIT_MODE))
                | ENABLE_WINDOW_INPUT
                | ENABLE_EXTENDED_FLAGS;
            let vt_output =
                output_mode | ENABLE_PROCESSED_OUTPUT | ENABLE_VIRTUAL_TERMINAL_PROCESSING;
            // SAFETY: handles and modes came from GetConsoleMode above.
            check(unsafe { SetConsoleMode(input, raw_input) })?;
            check(unsafe { SetConsoleMode(output, vt_output) })?;
            // Tree glyphs go out as UTF-8 bytes.
            // SAFETY: CP_UTF8 is a valid code page identifier.
            unsafe { SetConsoleOutputCP(CP_UTF8) };
            Ok(guard)
        }

        pub fn size(&self) -> Result<(u16, u16)> {
            let mut info = ConsoleScreenBufferInfo::default();
            // SAFETY: info is a writable CONSOLE_SCREEN_BUFFER_INFO.
            check(unsafe { GetConsoleScreenBufferInfo(self.output, &mut info) })?;
            let cols = i32::from(info.window.right) - i32::from(info.window.left) + 1;
            let rows = i32::from(info.window.bottom) - i32::from(info.window.top) + 1;
            Ok(if cols <= 0 || rows <= 0 {
                (80, 24)
            } else {
                (cols.min(i32::from(u16::MAX)) as u16,
                 rows.min(i32::from(u16::MAX)) as u16)
            })
        }

        pub fn wait(&mut self, timeout: Option<Duration>) -> Result<Event> {
            let deadline = timeout.map(|t| monotonic_nanos() + t.as_nanos() as u64);
            loop {
                if STOP.load(Ordering::Relaxed) {
                    return Ok(Event::Quit);
                }
                // Slice long waits so a console-close STOP is noticed.
                let ms = deadline.map_or(250, |d| {
                    d.saturating_sub(monotonic_nanos())
                        .div_ceil(1_000_000)
                        .min(250)
                });
                if ms == 0 {
                    return Ok(Event::Tick);
                }
                // SAFETY: input is the console input handle.
                match unsafe { WaitForSingleObject(self.input, ms as u32) } {
                    WAIT_TIMEOUT => {
                        if deadline.is_some_and(|d| monotonic_nanos() >= d) {
                            return Ok(Event::Tick);
                        }
                        continue;
                    }
                    WAIT_OBJECT_0 => {}
                    _ => return Err(unsafe { GetLastError() } as i32),
                }
                let mut record = InputRecord {
                    event_type: 0,
                    event: EventRecord { raw: [0; 4] },
                };
                let mut read = 0u32;
                // SAFETY: one writable INPUT_RECORD; input was signalled.
                check(unsafe { ReadConsoleInputW(self.input, &mut record, 1, &mut read) })?;
                if read == 0 {
                    continue;
                }
                match record.event_type {
                    WINDOW_BUFFER_SIZE_EVENT => return Ok(Event::Resize),
                    KEY_EVENT => {
                        // SAFETY: KEY_EVENT records carry a KEY_EVENT_RECORD.
                        let key = unsafe { record.event.key };
                        if key.key_down == 0 {
                            continue;
                        }
                        if matches!(key.unicode_char, 0x71 | 3) {
                            return Ok(Event::Quit); // q or Ctrl+C
                        }
                        if key.unicode_char == 26 {
                            continue; // Ctrl+Z does not exit here
                        }
                        // Bare modifiers are not keys.
                        if key.unicode_char == 0
                            && matches!(
                                key.virtual_key_code,
                                0x10 | 0x11 | 0x12 | 0x14 | 0x5B | 0x5C
                            )
                        {
                            continue;
                        }
                        return Ok(Event::Key);
                    }
                    _ => continue, // Mouse, focus, menu records.
                }
            }
        }
    }

    impl Terminal {
        /// Windows has no job control to suspend into.
        pub fn suspend(&mut self) {}
    }

    impl Drop for Terminal {
        fn drop(&mut self) {
            // Leave the alternate screen while VT processing is still on,
            // then hand the console back exactly as found.
            crate::write_all(1, b"\x1b[0m\x1b[?25h\x1b[?1049l");
            // SAFETY: saved values came from this console in enter();
            // own_input handles came from CreateFileW above.
            unsafe {
                SetConsoleMode(self.input, self.input_mode);
                SetConsoleMode(self.output, self.output_mode);
                SetConsoleOutputCP(self.output_cp);
                SetConsoleCtrlHandler(Some(stop), 0);
                if self.own_input {
                    CloseHandle(self.input);
                }
            }
        }
    }
}

pub use imp::*;

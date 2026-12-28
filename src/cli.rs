use crate::render::Style;
use alloc::{borrow::ToOwned, string::{String, ToString}, vec::Vec};
use core::time::Duration;

fn cat(parts: &[&str]) -> String {
    let mut s = String::new();
    for p in parts { s.push_str(p); }
    s
}

fn debug_str(value: &str) -> String {
    let mut s = String::from("\"");
    for c in value.chars() {
        match c {
            '"' => s.push_str("\\\""),
            '\\' => s.push_str("\\\\"),
            '\n' => s.push_str("\\n"),
            '\r' => s.push_str("\\r"),
            '\t' => s.push_str("\\t"),
            c if c.is_control() => {
                s.push_str("\\u{");
                let mut n = c as u32;
                let mut buf = [0u8; 6]; let mut i = buf.len();
                loop { i -= 1; buf[i] = b"0123456789abcdef"[(n & 15) as usize]; n >>= 4; if n == 0 { break; } }
                s.push_str(unsafe { core::str::from_utf8_unchecked(&buf[i..]) });
                s.push('}');
            }
            c => s.push(c),
        }
    }
    s.push('"');
    s
}

const HELP: &str = "Usage: omni-bonsai [OPTION]...
Grow a bonsai in your terminal. Press q or Ctrl+C to quit.

  -l, --live           show growth step by step
  -t, --time=SECONDS   time between live steps [0.03]
  -i, --infinite       keep growing new trees
  -w, --wait=SECONDS   pause between trees in infinite mode [4]
  -S, --screensaver    screensaver mode; equivalent to -li, quit on
                       any keypress, save/load progress
  -m, --message=TEXT   display a framed message
  -T, --text-origin=ROW,COL
                       display text from stdin at row ROW, column COL
  -g, --geometry=ROW,COL
                       place the plant base at row ROW, column COL
  -b, --base=INDEX     0 none, 1 wide pot (default), 2 round pot
  -c, --leaf=LIST      comma-separated leaf strings [&]
  -k, --colors=LIST    dark leaf, dark wood, light leaf, light wood [2,3,10,11]
                       each index is 0..255; --color is also accepted
  -M, --multiplier=INT branch multiplier; higher -> more branching (1-20) [5]
  -L, --life=INT       life; higher -> more growth (1-200) [32]
  -p, --print          print tree to terminal when finished
  -s, --seed=INT       reproduce a tree or sequence (unsigned 64-bit)
  -W, --save[=FILE]    save progress to file
                       [default: $XDG_CACHE_HOME/cbonsai or $HOME/.cache/cbonsai]
  -C, --load[=FILE]    load progress from file [default: same as --save]
  -v, --verbose        increase output verbosity
  -V, --version        print version
  -h, --help           print help

Growth times must be positive. A finished single tree waits for any key.";

pub struct Options {
    pub live: bool,
    pub infinite: bool,
    pub screensaver: bool,
    pub print: bool,
    pub step: Duration,
    pub wait: Duration,
    pub seed: Option<u64>,
    pub multiplier: i32,
    pub life: i32,
    /// Some(None) = default cache path, Some(Some(path)) = explicit file.
    pub save: Option<Option<String>>,
    pub load: Option<Option<String>>,
    pub text_origin: Option<(i32, i32)>,
    pub style: Style,
}

fn rowcol(s: &str) -> Option<(i32, i32)> {
    let (row, col) = s.split_once(',')?;
    let row: i32 = row.parse().ok()?;
    let col: i32 = col.parse().ok()?;
    (row >= 0 && col >= 0).then_some((row, col))
}

fn delay(s: &str) -> Option<Duration> {
    Duration::try_from_secs_f64(s.parse().ok()?)
        .ok()
        .filter(|d| !d.is_zero() && d.as_secs() <= i64::MAX as u64)
}

fn colors(s: &str) -> Option<[u8; 4]> {
    let mut values = s.split(',');
    let mut palette = [0; 4];
    for color in &mut palette {
        let token = values.next()?;
        *color = match token
            .strip_prefix("0x")
            .or_else(|| token.strip_prefix("0X"))
        {
            Some(hex) => u8::from_str_radix(hex, 16).ok()?,
            None => token.parse().ok()?,
        };
    }
    values.next().is_none().then_some(palette)
}

impl Options {
    pub fn parse(args: impl Iterator<Item = String>) -> Result<Option<Self>, String> {
        let args: Vec<String> = args.collect();
        let mut args = args.into_iter().peekable();
        let mut opts = Self {
            live: false,
            infinite: false,
            screensaver: false,
            print: false,
            step: Duration::from_millis(30),
            wait: Duration::from_secs(4),
            seed: None,
            multiplier: 5,
            life: 32,
            save: None,
            load: None,
            text_origin: None,
            style: Style::default(),
        };
        while let Some(arg) = args.next() {
            if arg == "--" {
                return match args.next() {
                    None => break,
                    Some(extra) => Err(cat(&["unexpected argument: ", &extra])),
                };
            }
            let mut attached = None;
            let flags = if let Some(long) = arg.strip_prefix("--") {
                let (name, value) = long
                    .split_once('=')
                    .map_or((long, None), |(k, v)| (k, Some(v)));
                attached = value;
                match name {
                    "live" => "l",
                    "time" => "t",
                    "infinite" => "i",
                    "wait" => "w",
                    "screensaver" => "S",
                    "message" => "m",
                    "text-origin" => "T",
                    "geometry" => "g",
                    "base" => "b",
                    "leaf" => "c",
                    "colors" | "color" => "k",
                    "multiplier" => "M",
                    "life" => "L",
                    "print" => "p",
                    "seed" => "s",
                    "save" => "W",
                    "load" => "C",
                    "verbose" => "v",
                    "version" => "V",
                    "help" => "h",
                    _ => return Err(cat(&["unknown option: ", &arg])),
                }
            } else {
                arg.strip_prefix('-')
                    .filter(|s| !s.is_empty())
                    .ok_or_else(|| cat(&["unexpected argument: ", &arg]))?
            };
            let mut flags = flags.chars();
            while let Some(flag) = flags.next() {
                if attached.is_some() && matches!(flag, 'l' | 'i' | 'S' | 'p' | 'v' | 'h' | 'V') {
                    return Err(cat(&["option -", &flag.to_string(), " takes no argument"]));
                }
                match flag {
                    'l' => {
                        opts.live = true;
                        continue;
                    }
                    'i' => {
                        opts.infinite = true;
                        continue;
                    }
                    'S' => {
                        opts.live = true;
                        opts.infinite = true;
                        opts.screensaver = true;
                        if opts.save.is_none() { opts.save = Some(None); }
                        if opts.load.is_none() { opts.load = Some(None); }
                        continue;
                    }
                    'p' => {
                        opts.print = true;
                        continue;
                    }
                    'v' => {
                        opts.style.verbose = opts.style.verbose.saturating_add(1);
                        continue;
                    }
                    'h' => {
                        crate::write_all(1, HELP.as_bytes());
                        crate::write_all(1, b"\n");
                        return Ok(None);
                    }
                    'V' => {
                        crate::write_all(1, b"omni-bonsai ");
                        crate::write_all(1, env!("CARGO_PKG_VERSION").as_bytes());
                        crate::write_all(1, b"\n");
                        return Ok(None);
                    }
                    't' | 'w' | 'm' | 'T' | 'g' | 'b' | 'c' | 'k' | 'M' | 'L' | 's' | 'W' | 'C' => (),
                    _ => return Err(cat(&["unknown option: -", &flag.to_string()])),
                }
                // -W/-C take an optional file: consume the next argument
                // only when it does not look like an option (as the original).
                let value = match attached {
                    Some(s) => Some(s.to_owned()),
                    None if !flags.as_str().is_empty() => Some(flags.as_str().to_owned()),
                    None if matches!(flag, 'W' | 'C')
                        && args.peek().is_none_or(|next| next.starts_with('-')) =>
                    {
                        None
                    }
                    None => Some(
                        args.next()
                            .ok_or_else(|| cat(&["missing argument for -", &flag.to_string()]))?,
                    ),
                };
                let Some(value) = value else {
                    match flag {
                        'W' => opts.save = Some(None),
                        'C' => opts.load = Some(None),
                        _ => unreachable!(),
                    }
                    break;
                };
                let invalid = || cat(&["invalid value for -", &flag.to_string(), ": ", &debug_str(&value)]);
                match flag {
                    't' => opts.step = delay(&value).ok_or_else(invalid)?,
                    'w' => opts.wait = delay(&value).ok_or_else(invalid)?,
                    'm' => opts.style.message = Some(value),
                    'b' => {
                        opts.style.base =
                            value.parse().ok().filter(|&n| n <= 2).ok_or_else(invalid)?
                    }
                    'c' => {
                        if value.chars().any(char::is_control) {
                            return Err(invalid());
                        }
                        let leaves: Vec<_> = value
                            .split(',')
                            .filter(|s| !s.is_empty())
                            .map(str::to_owned)
                            .collect();
                        if leaves.is_empty() {
                            return Err(invalid());
                        }
                        opts.style.leaves = leaves;
                    }
                    'k' => opts.style.colors = colors(&value).ok_or_else(invalid)?,
                    's' => opts.seed = Some(value.parse().map_err(|_| invalid())?),
                    'T' => opts.text_origin = Some(rowcol(&value).ok_or_else(invalid)?),
                    'g' => opts.style.geometry = Some(rowcol(&value).ok_or_else(invalid)?),
                    'M' => {
                        opts.multiplier = value
                            .parse()
                            .ok()
                            .filter(|&n| (1..=20).contains(&n))
                            .ok_or_else(invalid)?
                    }
                    'L' => {
                        opts.life = value
                            .parse()
                            .ok()
                            .filter(|&n| (1..=200).contains(&n))
                            .ok_or_else(invalid)?
                    }
                    'W' if !value.is_empty() => opts.save = Some(Some(value)),
                    'C' if !value.is_empty() => opts.load = Some(Some(value)),
                    'W' | 'C' => return Err(invalid()),
                    _ => unreachable!(),
                }
                break;
            }
        }
        Ok(Some(opts))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clustered_and_long_options() {
        let opts = Options::parse(
            [
                "-lit.005",
                "--wait=1.5",
                "-s0",
                "-c",
                "*,盆",
                "--color=0,0xff,10,11",
                "-b2",
                "--message",
                "hello there",
            ]
            .into_iter()
            .map(String::from),
        )
        .unwrap()
        .unwrap();
        assert!(opts.live && opts.infinite);
        assert_eq!(opts.step, Duration::from_millis(5));
        assert_eq!(opts.wait, Duration::from_millis(1500));
        assert_eq!(opts.seed, Some(0));
        assert_eq!(opts.style.colors, [0, 255, 10, 11]);
        assert_eq!(opts.style.leaves, ["*", "盆"]);
        assert_eq!(opts.style.base, 2);
        assert_eq!(opts.style.message.as_deref(), Some("hello there"));
    }

    #[test]
    fn new_flags() {
        let opts = Options::parse(
            ["-Spv", "-T1,2", "-g3,4", "-M9", "-L64", "-W", "-C", "save.txt"]
                .into_iter()
                .map(String::from),
        )
        .unwrap()
        .unwrap();
        assert!(opts.live && opts.infinite && opts.screensaver && opts.print);
        assert_eq!(opts.style.verbose, 1);
        assert_eq!(opts.text_origin, Some((1, 2)));
        assert_eq!(opts.style.geometry, Some((3, 4)));
        assert_eq!((opts.multiplier, opts.life), (9, 64));
        assert_eq!(opts.save, Some(None));
        assert_eq!(opts.load, Some(Some("save.txt".into())));
        assert!(Options::parse(["--", "foo"].into_iter().map(String::from)).is_err());
        assert!(Options::parse(["--"].into_iter().map(String::from)).unwrap().is_some());
        // -v is verbose, not version; screensaver alone enables save/load.
        let opts = Options::parse(["-S"].into_iter().map(String::from))
            .unwrap()
            .unwrap();
        assert_eq!(opts.save, Some(None));
        assert_eq!(opts.load, Some(None));
    }

    #[test]
    fn reject_invalid_values_before_changing_the_terminal() {
        for value in [
            "-w0",
            "-t-1",
            "-tNaN",
            "-tinf",
            "-s-1",
            "-b3",
            "-k2,3,10",
            "-k2,3,10,256",
            "-k1,2,3,4,5",
            "-c,,",
            "-c\x1b[2J",
            "-m",
            "--live=yes",
        ] {
            assert!(
                Options::parse(core::iter::once(value.to_string())).is_err(),
                "{value}"
            );
        }
    }
}

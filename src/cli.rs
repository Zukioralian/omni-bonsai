use crate::render::{named_palette, pot_color, Style};
use crate::tree::{Season, Shape, Species};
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
  -b, --base=INDEX     0 none, 1 wide pot (default), 2 round, 3 square,
                       4 tall, 5 shallow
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

New in 0.2.0:
      --species=NAME   bonsai, sakura, pine, maple, willow [bonsai]
      --season=NAME    spring, summer, autumn, winter [summer]
      --palette=NAME   sakura, autumn, pine, willow, neon, pastel,
                       sunset, ocean, matrix, mono, or none
      --no-palette     back to 256 colors, gradient off
      --gradient       truecolor gradient up the tree
      --animate        wind sway and falling leaves after growth
      --wind           wind sway only
      --falling        falling leaves, petals, or snow only
      --height=PCT     tree height, 50-200 percent [100]
      --crown=PCT      crown width, 50-200 percent [100]
      --lean=N         trunk lean, -10 (left) to 10 (right) [0]
      --pot=SHAPE      none, wide, round, square, tall, shallow
      --pot-color=C    terracotta, black, white, blue, green, gray,
                       brown, or #rrggbb
      --preset=NAME    classic, sakura-spring, pine-winter,
                       maple-autumn, willow, neon, pastel, mono
      --config=PATH    config file, key=value lines

Config is read from --config, else the first existing file of
$XDG_CONFIG_HOME/omni-bonsai/config and ~/.config/omni-bonsai/config
(%APPDATA%\\omni-bonsai\\config on Windows). Command line wins over
the file. Boolean keys take true or false, no-live and friends work
as keys too, and --no-live, --no-animate and friends turn a flag
back off. A # after a space starts a comment, except on message
lines, which take the rest of the line as written.

Long options may be abbreviated when the prefix is unambiguous, so
--anim is --animate. The last of --palette and -k wins. Ctrl+Z
suspends the program and gives the terminal back until fg.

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
    pub shape: Shape,
    pub wind: bool,
    pub falling: bool,
    /// Set by -l/-i/-W/-C themselves, not by the -S bundle, so that
    /// --no-screensaver only undoes what -S switched on.
    pub explicit_live: bool,
    pub explicit_infinite: bool,
    pub explicit_save: bool,
    pub explicit_load: bool,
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

const CONFIG_KEYS: &[&str] = &[
    "live", "time", "infinite", "wait", "screensaver", "message",
    "text-origin", "geometry", "base", "leaf", "colors", "color",
    "multiplier", "life", "print", "seed", "save", "load", "verbose",
    "species", "season", "palette", "gradient", "animate", "wind",
    "falling", "height", "crown", "lean", "pot", "pot-color", "preset",
];

const BOOL_KEYS: &[&str] = &[
    "live", "infinite", "screensaver", "print", "verbose", "gradient",
    "animate", "wind", "falling",
];

const LONG_NAMES: &[&str] = &[
    "live", "time", "infinite", "wait", "screensaver", "message",
    "text-origin", "geometry", "base", "leaf", "colors", "color",
    "multiplier", "life", "print", "seed", "save", "load", "verbose",
    "version", "help", "species", "season", "palette", "no-palette",
    "gradient", "animate", "wind", "falling", "height", "crown",
    "lean", "pot", "pot-color", "preset", "config",
    "no-live", "no-infinite", "no-screensaver", "no-print",
    "no-verbose", "no-gradient", "no-animate", "no-wind", "no-falling",
];

/// Long options that must have a value, attached or in the next argument.
const VALUE_NAMES: &[&str] = &[
    "time", "wait", "message", "text-origin", "geometry", "base",
    "leaf", "colors", "color", "multiplier", "life", "seed",
    "species", "season", "palette", "height", "crown", "lean", "pot",
    "pot-color", "preset", "config",
];

pub enum Resolved {
    Name(&'static str),
    Ambiguous,
    Unknown,
}

/// Exact name, or an unambiguous prefix of one: --anim is --animate.
pub fn resolve_long(name: &str) -> Resolved {
    if let Some(&exact) = LONG_NAMES.iter().find(|&&n| n == name) {
        return Resolved::Name(exact);
    }
    if name.is_empty() {
        return Resolved::Unknown;
    }
    let mut found = None;
    for &candidate in LONG_NAMES {
        if candidate.starts_with(name) {
            if found.is_some() {
                return Resolved::Ambiguous;
            }
            found = Some(candidate);
        }
    }
    match found {
        Some(name) => Resolved::Name(name),
        None => Resolved::Unknown,
    }
}

/// What main needs to know before parsing: whether help or version was
/// asked for, and where the config file is. Values of other options
/// are skipped as values, so --message --help shows a tree and
/// --message --config=x does not read x as a config.
pub enum Scan {
    Meta,
    /// Parsing will fail on its own; do not read any config.
    SkipConfig,
    Explicit(String),
    Default,
}

fn is_meta_arg(arg: &str) -> bool {
    if matches!(arg, "-h" | "-V") {
        return true;
    }
    match arg.strip_prefix("--") {
        Some(long) if !long.contains('=') => {
            matches!(resolve_long(long), Resolved::Name("help" | "version"))
        }
        _ => false,
    }
}

pub fn scan(args: &[String]) -> Scan {
    let mut explicit = None;
    let mut i = 0;
    while i < args.len() {
        let arg = &args[i];
        i += 1;
        if arg == "--" {
            break;
        }
        if let Some(long) = arg.strip_prefix("--") {
            let (name, attached) = long
                .split_once('=')
                .map_or((long, None), |(k, v)| (k, Some(v)));
            let name = match resolve_long(name) {
                Resolved::Name(name) => name,
                _ => return Scan::SkipConfig,
            };
            match name {
                "help" | "version" => {
                    return if attached.is_none() {
                        Scan::Meta
                    } else {
                        Scan::SkipConfig
                    };
                }
                "config" => match attached {
                    Some(path) => explicit = Some(path.to_owned()),
                    None => match args.get(i) {
                        // --config --help asks for help, not a file
                        // named --help. --config=--help is the file.
                        Some(next) if is_meta_arg(next) => {
                            return Scan::Meta;
                        }
                        Some(next) if !next.starts_with('-') || next == "-" => {
                            explicit = Some(next.clone());
                            i += 1;
                        }
                        _ => return Scan::SkipConfig,
                    },
                },
                _ if VALUE_NAMES.contains(&name) => {
                    if attached.is_none() {
                        if i >= args.len() {
                            return Scan::SkipConfig;
                        }
                        i += 1; // the value, whatever it looks like
                    }
                }
                "save" | "load" => {
                    // Optional value: the next argument counts only
                    // when it does not look like an option.
                    if attached.is_none()
                        && args.get(i).is_some_and(|next| !next.starts_with('-'))
                    {
                        i += 1;
                    }
                }
                _ => {}
            }
            continue;
        }
        if let Some(cluster) = arg.strip_prefix('-').filter(|s| !s.is_empty()) {
            let mut chars = cluster.chars();
            let mut consumed_next = false;
            while let Some(flag) = chars.next() {
                match flag {
                    'h' | 'V' => return Scan::Meta,
                    'l' | 'i' | 'S' | 'p' | 'v' => {}
                    't' | 'w' | 'm' | 'T' | 'g' | 'b' | 'c' | 'k' | 'M' | 'L'
                    | 's' => {
                        if chars.as_str().is_empty() {
                            if i >= args.len() {
                                return Scan::SkipConfig;
                            }
                            consumed_next = true;
                        }
                        break;
                    }
                    'W' | 'C' => {
                        if chars.as_str().is_empty()
                            && args.get(i).is_some_and(|next| !next.starts_with('-'))
                        {
                            consumed_next = true;
                        }
                        break;
                    }
                    _ => return Scan::SkipConfig,
                }
            }
            if consumed_next {
                i += 1;
            }
            continue;
        }
        return Scan::SkipConfig; // positional argument; parse reports it
    }
    match explicit {
        Some(path) => Scan::Explicit(path),
        None => Scan::Default,
    }
}

/// Config lines become long options in front of the command line, so
/// later values win and ordering inside the file is preserved.
/// Errors name the file and the line.
fn config_args(text: &str, source: &str) -> Result<Vec<String>, String> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut out = Vec::new();
    for (index, line) in text.lines().enumerate() {
        let at = |what: &str| {
            let mut msg = cat(&[source, ":"]);
            crate::render::push_uint(&mut msg, index as u64 + 1);
            msg.push_str(": ");
            msg.push_str(what);
            msg
        };
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let (key, raw) = line
            .split_once('=')
            .ok_or_else(|| at(&cat(&["bad config line: ", trimmed])))?;
        let key = key.trim();
        // A # after a space starts a comment. Message lines are the
        // exception: the rest of the line is the message, spaces and
        // all, minus one separator space after the =.
        let value = if key == "message" {
            raw.strip_prefix(' ').unwrap_or(raw).to_owned()
        } else {
            let cut = raw
                .find(" #")
                .or_else(|| raw.find("\t#"))
                .unwrap_or(raw.len());
            raw[..cut].trim().to_owned()
        };
        let generated = if let Some(base) = key.strip_prefix("no-") {
            if !BOOL_KEYS.contains(&base) && base != "palette" {
                return Err(at(&cat(&["unknown config key: ", key])));
            }
            match (base, value.as_str()) {
                ("palette", "true") => cat(&["--", key]),
                ("palette", _) => {
                    return Err(at("no-palette=false needs a palette name; use palette=NAME"))
                }
                (_, "true") => cat(&["--", key]),
                (_, "false") => cat(&["--", base]),
                _ => return Err(at(&cat(&["bad config value for ", key, ": ", &value]))),
            }
        } else if BOOL_KEYS.contains(&key) {
            match value.as_str() {
                "true" => cat(&["--", key]),
                "false" => cat(&["--no-", key]),
                _ => return Err(at(&cat(&["bad config value for ", key, ": ", &value]))),
            }
        } else if CONFIG_KEYS.contains(&key) {
            // save= and load= with nothing after the = mean the
            // default cache file, same as --save= on the command line.
            cat(&["--", key, "=", &value])
        } else {
            return Err(at(&cat(&["unknown config key: ", key])));
        };
        // Validate the line on its own so a bad value is reported
        // with its file and line, not as a bare command-line error.
        if let Err(error) = Options::parse(core::iter::once(generated.clone()), None) {
            return Err(at(&error));
        }
        out.push(generated);
    }
    Ok(out)
}

impl Options {
    fn preset(&mut self, name: &str) -> Result<(), String> {
        // A preset is a starting point; later options override it.
        match name {
            "classic" => {
                // Back to the 0.1.0 tree, whatever came before it:
                // species, season, palette, colors, leaves, pot,
                // shape, and animation all reset. Message, geometry,
                // and verbosity are content, not style, and stay.
                let message = self.style.message.take();
                let geometry = self.style.geometry;
                let verbose = self.style.verbose;
                self.style = Style::default();
                self.style.message = message;
                self.style.geometry = geometry;
                self.style.verbose = verbose;
                self.shape = Shape::default();
                self.wind = false;
                self.falling = false;
            }
            "sakura-spring" => {
                self.shape.species = Species::Sakura;
                self.style.season = Season::Spring;
                self.style.palette = named_palette("sakura");
                self.style.gradient = true;
                self.wind = true;
                self.falling = true;
            }
            "pine-winter" => {
                self.shape.species = Species::Pine;
                self.style.season = Season::Winter;
                self.style.palette = None;
                self.style.gradient = false;
                self.wind = false;
                self.falling = true;
            }
            "maple-autumn" => {
                self.shape.species = Species::Maple;
                self.style.season = Season::Autumn;
                self.style.palette = named_palette("autumn");
                self.style.gradient = true;
                self.wind = true;
                self.falling = true;
            }
            "willow" => {
                self.shape.species = Species::Willow;
                self.style.season = Season::Summer;
                self.style.palette = named_palette("willow");
                self.style.gradient = true;
                self.wind = true;
                self.falling = false;
            }
            "neon" | "pastel" | "mono" => {
                self.style.palette = named_palette(name);
                self.style.gradient = true;
                self.wind = true;
                self.falling = true;
            }
            _ => return Err(cat(&["unknown preset: ", name])),
        }
        self.style.species = self.shape.species;
        Ok(())
    }

    /// Long options that have no short form. Returns true when handled.
    fn long_only(
        &mut self,
        name: &str,
        value: Option<&str>,
        arg: &str,
    ) -> Result<bool, String> {
        let invalid = |what: &str| cat(&["invalid value for --", name, ": ", what]);
        fn need<'a>(name: &str, value: Option<&'a str>) -> Result<&'a str, String> {
            value.ok_or_else(|| cat(&["missing argument for --", name]))
        }
        let need = |value| need(name, value);
        // --no-live, --no-animate and friends, also from config false.
        if let Some(base) = name.strip_prefix("no-") {
            if value.is_some() {
                return Err(cat(&["option --", name, " takes no argument"]));
            }
            match base {
                "live" => self.live = false,
                "infinite" => self.infinite = false,
                "screensaver" => {
                    // Undo the whole -S bundle, except the parts the
                    // user switched on themselves with -l/-i/-W/-C.
                    self.screensaver = false;
                    if !self.explicit_live {
                        self.live = false;
                    }
                    if !self.explicit_infinite {
                        self.infinite = false;
                    }
                    if !self.explicit_save {
                        self.save = None;
                    }
                    if !self.explicit_load {
                        self.load = None;
                    }
                }
                "palette" => {
                    self.style.palette = None;
                    self.style.gradient = false;
                }
                "print" => self.print = false,
                "verbose" => self.style.verbose = 0,
                "gradient" => self.style.gradient = false,
                "animate" => {
                    self.wind = false;
                    self.falling = false;
                }
                "wind" => self.wind = false,
                "falling" => self.falling = false,
                _ => return Err(cat(&["unknown option: ", arg])),
            }
            return Ok(true);
        }
        match name {
            "gradient" | "animate" | "wind" | "falling" => {
                if value.is_some() {
                    return Err(cat(&["option --", name, " takes no argument"]));
                }
                match name {
                    "gradient" => self.style.gradient = true,
                    "animate" => {
                        self.wind = true;
                        self.falling = true;
                    }
                    "wind" => self.wind = true,
                    _ => self.falling = true,
                }
            }
            "species" => {
                let v = need(value)?;
                self.shape.species = Species::parse(v).ok_or_else(|| invalid(v))?;
                self.style.species = self.shape.species;
            }
            "season" => {
                let v = need(value)?;
                self.style.season = Season::parse(v).ok_or_else(|| invalid(v))?;
            }
            "palette" => {
                let v = need(value)?;
                if v == "none" {
                    self.style.palette = None;
                    self.style.gradient = false;
                } else {
                    self.style.palette =
                        Some(named_palette(v).ok_or_else(|| invalid(v))?);
                    // A palette implies the gradient until
                    // --no-gradient asks for flat palette colors.
                    self.style.gradient = true;
                }
            }
            "height" => {
                let v = need(value)?;
                self.shape.height = v
                    .parse()
                    .ok()
                    .filter(|n| (50..=200).contains(n))
                    .ok_or_else(|| invalid(v))?;
            }
            "crown" => {
                let v = need(value)?;
                self.shape.crown = v
                    .parse()
                    .ok()
                    .filter(|n| (50..=200).contains(n))
                    .ok_or_else(|| invalid(v))?;
            }
            "lean" => {
                let v = need(value)?;
                self.shape.lean = v
                    .parse()
                    .ok()
                    .filter(|n| (-10..=10).contains(n))
                    .ok_or_else(|| invalid(v))?;
            }
            "pot" => {
                let v = need(value)?;
                self.style.base = match v {
                    "none" => 0,
                    "wide" => 1,
                    "round" => 2,
                    "square" => 3,
                    "tall" => 4,
                    "shallow" => 5,
                    _ => v.parse().ok().filter(|&n| n <= 5).ok_or_else(|| invalid(v))?,
                };
            }
            "pot-color" => {
                let v = need(value)?;
                self.style.pot_color = if v == "none" {
                    None
                } else {
                    Some(pot_color(v).ok_or_else(|| invalid(v))?)
                };
            }
            "preset" => self.preset(need(value)?)?,
            // Read by main before parsing; accepted and ignored here.
            "config" => {
                need(value)?;
            }
            _ => return Ok(false),
        }
        Ok(true)
    }

    pub fn parse(
        args: impl Iterator<Item = String>,
        config: Option<(&str, &str)>,
    ) -> Result<Option<Self>, String> {
        let mut all = match config {
            Some((source, text)) => config_args(text, source)?,
            None => Vec::new(),
        };
        all.extend(args);
        let mut args = all.into_iter().peekable();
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
            shape: Shape::default(),
            wind: false,
            falling: false,
            explicit_live: false,
            explicit_infinite: false,
            explicit_save: false,
            explicit_load: false,
        };
        while let Some(arg) = args.next() {
            if arg == "--" {
                return match args.next() {
                    None => break,
                    Some(extra) => Err(cat(&["unexpected argument: ", &extra])),
                };
            }
            let mut attached: Option<String> = None;
            // Resolved long name, when this argument is a long option.
            let mut long_name: Option<&'static str> = None;
            if let Some(long) = arg.strip_prefix("--") {
                let (raw_name, value) = long
                    .split_once('=')
                    .map_or((long, None), |(k, v)| (k, Some(v)));
                let name = match resolve_long(raw_name) {
                    Resolved::Name(name) => name,
                    Resolved::Ambiguous => {
                        return Err(cat(&["ambiguous option: ", &arg]))
                    }
                    Resolved::Unknown => {
                        return Err(cat(&["unknown option: ", &arg]))
                    }
                };
                long_name = Some(name);
                // Boolean long options accept =true and =false;
                // --live=false is --no-live, --no-live=false is --live.
                let (name, value) = match value {
                    Some(v @ ("true" | "false")) => {
                        let base = name.strip_prefix("no-").unwrap_or(name);
                        if BOOL_KEYS.contains(&base) {
                            let on = (v == "true") != name.starts_with("no-");
                            let resolved = if on {
                                base
                            } else {
                                LONG_NAMES
                                    .iter()
                                    .find(|n| {
                                        n.strip_prefix("no-") == Some(base)
                                    })
                                    .copied()
                                    .unwrap()
                            };
                            long_name = Some(resolved);
                            (resolved, None)
                        } else {
                            (name, Some(v))
                        }
                    }
                    other => (name, other),
                };
                let needs = matches!(
                    name,
                    "species" | "season" | "palette" | "height" | "crown"
                        | "lean" | "pot" | "pot-color" | "preset" | "config"
                );
                if value.is_none()
                    && name == "config"
                    && args.peek().is_some_and(|next| is_meta_arg(next))
                {
                    // Same reading as the scan: --config --help is
                    // help, --config=--help is a file named --help.
                    let meta = args.next().unwrap();
                    if meta == "-V"
                        || matches!(
                            resolve_long(meta.trim_start_matches('-')),
                            Resolved::Name("version")
                        )
                    {
                        crate::write_all(1, b"omni-bonsai ");
                        crate::write_all(1, env!("CARGO_PKG_VERSION").as_bytes());
                        crate::write_all(1, b"\n");
                    } else {
                        crate::write_all(1, HELP.as_bytes());
                        crate::write_all(1, b"\n");
                    }
                    return Ok(None);
                }
                let value = match value {
                    Some(v) => Some(v.to_owned()),
                    None if needs => Some(args.next().ok_or_else(|| {
                        cat(&["missing argument for --", name])
                    })?),
                    None => None,
                };
                if opts.long_only(name, value.as_deref(), &arg)? {
                    continue;
                }
                attached = value;
            }
            let flags = if let Some(name) = long_name {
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
                        opts.explicit_live = true;
                        continue;
                    }
                    'i' => {
                        opts.infinite = true;
                        opts.explicit_infinite = true;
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
                let value = match attached.take() {
                    Some(s) => Some(s),
                    // -W=file and -s=42: the = is a separator, not
                    // part of the value, so -W= alone is the default
                    // file rather than a file named "=".
                    None if !flags.as_str().is_empty() => Some(
                        flags
                            .as_str()
                            .strip_prefix('=')
                            .unwrap_or(flags.as_str())
                            .to_owned(),
                    ),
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
                        'W' => {
                            opts.save = Some(None);
                            opts.explicit_save = true;
                        }
                        'C' => {
                            opts.load = Some(None);
                            opts.explicit_load = true;
                        }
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
                            value.parse().ok().filter(|&n| n <= 5).ok_or_else(invalid)?
                    }
                    'c' => {
                        if value.chars().any(|c| {
                            c.is_control()
                                || matches!(c, '\u{202a}'..='\u{202e}'
                                    | '\u{2066}'..='\u{2069}')
                        }) {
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
                        opts.style.leaves_explicit = true;
                    }
                    'k' => {
                            opts.style.colors = colors(&value).ok_or_else(invalid)?;
                            opts.style.colors_explicit = true;
                            // The last of -k and --palette wins.
                            opts.style.palette = None;
                            opts.style.gradient = false;
                        }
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
                    'W' => {
                        opts.save = Some((!value.is_empty()).then_some(value));
                        opts.explicit_save = true;
                    }
                    'C' => {
                        opts.load = Some((!value.is_empty()).then_some(value));
                        opts.explicit_load = true;
                    }
                    _ => unreachable!(),
                }
                break;
            }
        }
        opts.style.settle_leaves();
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
            None,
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
            None,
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
        assert!(Options::parse(["--", "foo"].into_iter().map(String::from), None).is_err());
        assert!(Options::parse(["--"].into_iter().map(String::from), None).unwrap().is_some());
        // -v is verbose, not version; screensaver alone enables save/load.
        let opts = Options::parse(["-S"].into_iter().map(String::from), None)
            .unwrap()
            .unwrap();
        assert_eq!(opts.save, Some(None));
        assert_eq!(opts.load, Some(None));
    }

    #[test]
    fn species_season_shape_pot_and_preset() {
        let opts = Options::parse(
            [
                "--species", "sakura", "--season=winter", "--height=150",
                "--crown", "80", "--lean=-3", "--pot=tall",
                "--pot-color=#b06042", "--animate", "--no-falling",
            ]
            .into_iter()
            .map(String::from),
            None,
        )
        .unwrap()
        .unwrap();
        assert_eq!(opts.shape.species, Species::Sakura);
        assert_eq!(opts.style.season, Season::Winter);
        assert_eq!((opts.shape.height, opts.shape.crown, opts.shape.lean), (150, 80, -3));
        assert_eq!(opts.style.base, 4);
        assert_eq!(opts.style.pot_color, Some([176, 96, 66]));
        assert!(opts.wind && !opts.falling);
        assert_eq!(opts.style.leaves, ["❄"]);

        let opts = Options::parse(
            ["--preset=maple-autumn", "--season=summer"]
                .into_iter()
                .map(String::from),
            None,
        )
        .unwrap()
        .unwrap();
        assert_eq!(opts.shape.species, Species::Maple);
        assert_eq!(opts.style.season, Season::Summer);
        assert!(opts.wind && opts.falling && opts.style.gradient);
    }

    #[test]
    fn config_then_cli_wins() {
        let config = "# comment\nspecies=pine\nseason=winter\nanimate=true\nheight=120\n";
        let opts = Options::parse(
            ["--season=spring", "--no-animate"].into_iter().map(String::from),
            Some(("test-config", config)),
        )
        .unwrap()
        .unwrap();
        assert_eq!(opts.shape.species, Species::Pine);
        assert_eq!(opts.style.season, Season::Spring);
        assert_eq!(opts.shape.height, 120);
        assert!(!opts.wind && !opts.falling);
        for bad in ["nope=1\n", "species\n", "animate=yes\n", "height=999\n"] {
            assert!(
                Options::parse(core::iter::empty(), Some(("test-config", bad))).is_err(),
                "{bad}"
            );
        }
    }

    fn parse(args: &[&str]) -> Options {
        Options::parse(args.iter().map(|s| s.to_string()), None)
            .unwrap()
            .unwrap()
    }

    #[test]
    fn scan_knows_values_from_options() {
        let scan = |args: &[&str]| {
            scan(&args.iter().map(|s| s.to_string()).collect::<Vec<_>>())
        };
        // Help inside a value is a value, clustered -lh is help.
        assert!(matches!(scan(&["--message", "--help"]), Scan::Default));
        assert!(matches!(scan(&["-m", "--help"]), Scan::Default));
        assert!(matches!(scan(&["-lh"]), Scan::Meta));
        assert!(matches!(scan(&["--config", "--help"]), Scan::Meta));
        assert!(matches!(scan(&["--hel"]), Scan::Meta));
        assert!(matches!(
            scan(&["--message", "--config=nope"]),
            Scan::Default
        ));
        assert!(matches!(
            scan(&["--", "--help"]),
            Scan::Default
        ));
        match scan(&["--conf", "mine.cfg", "-l"]) {
            Scan::Explicit(path) => assert_eq!(path, "mine.cfg"),
            _ => panic!("abbreviated --config not found"),
        }
        match scan(&["-W", "save.txt", "--config=other.cfg"]) {
            Scan::Explicit(path) => assert_eq!(path, "other.cfg"),
            _ => panic!("--config not found"),
        }
    }

    #[test]
    fn no_screensaver_undoes_the_bundle() {
        let opts = parse(&["-S", "--no-screensaver"]);
        assert!(!opts.screensaver && !opts.live && !opts.infinite);
        assert_eq!(opts.save, None);
        assert_eq!(opts.load, None);
        // Parts switched on by hand stay on.
        let opts = parse(&["-l", "-S", "--no-screensaver"]);
        assert!(opts.live && !opts.infinite);
        let opts = parse(&["-S", "-W", "mine", "--no-screensaver"]);
        assert_eq!(opts.save, Some(Some("mine".into())));
        assert_eq!(opts.load, None);
        let opts = parse(&["--screensaver=false"]);
        assert!(!opts.screensaver && !opts.live);
    }

    #[test]
    fn palette_and_colors_last_one_wins() {
        let opts = parse(&["--palette=neon", "-k", "1,2,3,4"]);
        assert!(opts.style.palette.is_none() && !opts.style.gradient);
        assert_eq!(opts.style.colors, [1, 2, 3, 4]);
        let opts = parse(&["-k", "1,2,3,4", "--palette=neon"]);
        assert!(opts.style.palette.is_some() && opts.style.gradient);
        let opts = parse(&["--palette=neon", "--no-gradient"]);
        assert!(opts.style.palette.is_some() && !opts.style.gradient);
        let opts = parse(&["--palette=neon", "--no-palette"]);
        assert!(opts.style.palette.is_none() && !opts.style.gradient);
        let opts = parse(&["--palette=neon", "--palette=none"]);
        assert!(opts.style.palette.is_none());
    }

    #[test]
    fn preset_classic_resets_everything_visual() {
        let opts = parse(&[
            "--species=sakura", "--season=winter", "--palette=neon",
            "-k", "1,2,3,4", "-c", "*", "--pot=square",
            "--pot-color=blue", "--height=150", "--crown=60",
            "--lean=5", "--animate", "--preset=classic",
        ]);
        assert_eq!(opts.shape.species, Species::Bonsai);
        assert_eq!(opts.style.season, Season::Summer);
        assert!(opts.style.palette.is_none() && !opts.style.gradient);
        assert_eq!(opts.style.colors, [2, 3, 10, 11]);
        assert_eq!(opts.style.leaves, ["&"]);
        assert_eq!(opts.style.base, 1);
        assert_eq!(opts.style.pot_color, None);
        assert_eq!((opts.shape.height, opts.shape.crown, opts.shape.lean), (100, 100, 0));
        assert!(!opts.wind && !opts.falling);
    }

    #[test]
    fn abbreviations_and_attached_short_values() {
        let opts = parse(&["--anim", "--spec=sakura", "--no-fall"]);
        assert_eq!(opts.shape.species, Species::Sakura);
        assert!(opts.wind && !opts.falling);
        assert!(Options::parse(
            ["--po=square"].into_iter().map(String::from),
            None
        )
        .is_err());
        let opts = parse(&["-W=", "-C=", "-s=42"]);
        assert_eq!(opts.save, Some(None));
        assert_eq!(opts.load, Some(None));
        assert_eq!(opts.seed, Some(42));
        let opts = parse(&["-W=mine.txt"]);
        assert_eq!(opts.save, Some(Some("mine.txt".into())));
        let opts = parse(&["--save=", "--load="]);
        assert_eq!(opts.save, Some(None));
        assert_eq!(opts.load, Some(None));
    }

    #[test]
    fn config_bom_comments_no_keys_and_message_spaces() {
        let config = "\u{feff}species=pine # a comment\nno-live=true\n\
                      save=\nload=\nmessage=  spaced out  \n";
        let opts = Options::parse(
            core::iter::empty(),
            Some(("mine.cfg", config)),
        )
        .unwrap()
        .unwrap();
        assert_eq!(opts.shape.species, Species::Pine);
        assert!(!opts.live);
        assert_eq!(opts.save, Some(None));
        assert_eq!(opts.load, Some(None));
        assert_eq!(opts.style.message.as_deref(), Some(" spaced out  "));
        // Errors name the file and the line.
        for (config, line) in [
            ("species=pine\nnope=1\n", "mine.cfg:2:"),
            ("height=999\n", "mine.cfg:1:"),
            ("animate=yes\n", "mine.cfg:1:"),
            ("just words\n", "mine.cfg:1:"),
        ] {
            let error = Options::parse(
                core::iter::empty(),
                Some(("mine.cfg", config)),
            )
            .err()
            .unwrap();
            assert!(error.starts_with(line), "{error}");
        }
    }

    #[test]
    fn reject_invalid_values_before_changing_the_terminal() {
        for value in [
            "-w0",
            "-t-1",
            "-tNaN",
            "-tinf",
            "-s-1",
            "-b6",
            "-k2,3,10",
            "-k2,3,10,256",
            "-k1,2,3,4,5",
            "-c,,",
            "-c\x1b[2J",
            "-m",
            "--live=yes",
            "--species=oak",
            "--season=monsoon",
            "--height=10",
            "--lean=99",
            "--pot=roundish",
            "--pot-color=purple",
            "--preset=nope",
            "--animate=yes",
            "--species",
        ] {
            assert!(
                Options::parse(core::iter::once(value.to_string()), None).is_err(),
                "{value}"
            );
        }
    }
}

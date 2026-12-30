use crate::tree::{Mark, Season, Species, Step};
use alloc::{string::{String, ToString}, vec, vec::Vec};
#[cfg(not(windows))]
use core::sync::atomic::{AtomicBool, Ordering};

#[cfg(not(windows))]
unsafe extern "C" {
    fn setlocale(category: i32, locale: *const core::ffi::c_char) -> *mut core::ffi::c_char;
    fn wcwidth(c: i32) -> i32;
}

fn width(c: char) -> i32 {
    if c.is_ascii() {
        return 1;
    }
    // Species and season glyphs are one cell in terminals, whatever
    // wcwidth under the C locale claims.
    if matches!(c, '✿' | '❄' | '✦' | '♣' | '¦') {
        return 1;
    }
    // East Asian Wide/Fullwidth ranges: wcwidth under the C locale
    // reports these as 1, which breaks wrapping in tests and in
    // terminals started without a UTF-8 locale.
    let wide = matches!(c,
        '\u{1100}'..='\u{115f}' | '\u{2e80}'..='\u{a4cf}' | '\u{ac00}'..='\u{d7a3}'
        | '\u{f900}'..='\u{faff}' | '\u{fe30}'..='\u{fe6f}' | '\u{ff00}'..='\u{ff60}'
        | '\u{ffe0}'..='\u{ffe6}' | '\u{20000}'..='\u{3fffd}');
    if wide {
        return 2;
    }
    #[cfg(windows)]
    {
        // msvcrt has no wcwidth. Tree glyphs are one cell; combining
        // marks are zero, everything else one.
        let combining = matches!(c,
            '\u{300}'..='\u{36f}' | '\u{483}'..='\u{489}'
            | '\u{591}'..='\u{5bd}' | '\u{610}'..='\u{61a}'
            | '\u{64b}'..='\u{65f}' | '\u{20d0}'..='\u{20f0}'
            | '\u{fe00}'..='\u{fe0f}' | '\u{fe20}'..='\u{fe2f}');
        i32::from(!combining)
    }
    #[cfg(not(windows))]
    {
        static LOCALE: AtomicBool = AtomicBool::new(false);
        if !LOCALE.swap(true, Ordering::Relaxed) {
            unsafe { setlocale(0, c"".as_ptr()) };
        }
        unsafe { wcwidth(c as i32).max(0) }
    }
}

fn columns(s: &str) -> i32 {
    s.chars().map(width).sum()
}

pub type Rgb = [u8; 3];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Palette {
    pub leaf_dark: Rgb,
    pub leaf_light: Rgb,
    pub wood_dark: Rgb,
    pub wood_light: Rgb,
}

const fn palette(leaf_dark: Rgb, leaf_light: Rgb, wood_dark: Rgb, wood_light: Rgb) -> Palette {
    Palette { leaf_dark, leaf_light, wood_dark, wood_light }
}

pub fn named_palette(name: &str) -> Option<Palette> {
    Some(match name {
        "sakura" => palette([214, 110, 160], [255, 183, 213], [92, 64, 51], [140, 102, 80]),
        "autumn" => palette([178, 62, 32], [240, 140, 40], [88, 56, 36], [132, 92, 58]),
        "pine" => palette([24, 84, 52], [62, 150, 92], [74, 50, 36], [116, 84, 58]),
        "willow" => palette([70, 128, 64], [150, 205, 110], [90, 70, 48], [138, 112, 78]),
        "neon" => palette([0, 200, 160], [120, 255, 220], [120, 60, 200], [210, 140, 255]),
        "pastel" => palette([140, 200, 160], [200, 240, 210], [170, 140, 120], [215, 190, 165]),
        "sunset" => palette([200, 80, 60], [255, 170, 90], [100, 60, 70], [160, 105, 100]),
        "ocean" => palette([30, 120, 160], [110, 210, 230], [70, 80, 100], [120, 140, 165]),
        "matrix" => palette([0, 140, 40], [80, 255, 120], [0, 90, 30], [40, 180, 80]),
        "mono" => palette([110, 110, 110], [220, 220, 220], [80, 80, 80], [170, 170, 170]),
        _ => return None,
    })
}

/// Truecolor palette implied by species and season. The classic bonsai
/// in summer keeps the 256-color output of the original flags. Every
/// season looks different for every species: pine needles turn golden
/// in autumn, sakura is pink in spring and green in summer.
fn implied_palette(species: Species, season: Season) -> Option<Palette> {
    match season {
        // Pine keeps its needles under the snow.
        Season::Winter if species == Species::Pine => Some(palette(
            [24, 84, 52],
            [170, 215, 195],
            [70, 54, 44],
            [120, 98, 80],
        )),
        Season::Winter => Some(palette(
            [235, 244, 255],
            [255, 255, 255],
            [70, 54, 44],
            [120, 98, 80],
        )),
        Season::Autumn if species == Species::Pine => Some(palette(
            [72, 108, 48],
            [158, 172, 82],
            [74, 50, 36],
            [116, 84, 58],
        )),
        Season::Autumn => named_palette("autumn"),
        Season::Spring if species == Species::Sakura => named_palette("sakura"),
        Season::Spring => Some(palette(
            [90, 175, 85],
            [175, 235, 150],
            [92, 64, 51],
            [140, 102, 80],
        )),
        Season::Summer => match species {
            Species::Bonsai => None,
            // Summer sakura is a green tree; the pink is spring.
            Species::Sakura => Some(palette(
                [58, 138, 68],
                [138, 212, 128],
                [92, 64, 51],
                [140, 102, 80],
            )),
            Species::Pine => named_palette("pine"),
            Species::Maple => Some(palette(
                [60, 140, 60],
                [140, 215, 110],
                [88, 56, 36],
                [132, 92, 58],
            )),
            Species::Willow => named_palette("willow"),
        },
    }
}

/// Leaf glyph for a species in a season, also what falls from it.
fn leaf_glyph(species: Species, season: Season) -> &'static str {
    match (species, season) {
        (Species::Pine, _) => "♣",
        (_, Season::Winter) => "❄",
        (Species::Sakura, Season::Spring) => "✿",
        (Species::Sakura, Season::Autumn) => "✦",
        (Species::Maple, _) => "✦",
        (Species::Willow, _) => "|",
        _ => "&",
    }
}

pub fn pot_color(name: &str) -> Option<Rgb> {
    if let Some(hex) = name.strip_prefix('#') {
        if hex.len() == 6 {
            let n = u32::from_str_radix(hex, 16).ok()?;
            return Some([(n >> 16) as u8, (n >> 8) as u8, n as u8]);
        }
        return None;
    }
    Some(match name {
        "terracotta" => [176, 96, 66],
        "black" => [45, 45, 50],
        "white" => [232, 230, 225],
        "blue" => [70, 110, 180],
        "green" => [70, 140, 95],
        "gray" | "grey" => [130, 130, 135],
        "brown" => [120, 82, 56],
        _ => return None,
    })
}

pub struct Style {
    pub base: u8,
    pub colors: [u8; 4],
    pub colors_explicit: bool,
    pub leaves: Vec<String>,
    pub leaves_explicit: bool,
    pub species: Species,
    pub season: Season,
    pub palette: Option<Palette>,
    pub gradient: bool,
    pub pot_color: Option<Rgb>,
    pub message: Option<String>,
    /// -g ROW,COL: place the plant base there instead of bottom center.
    pub geometry: Option<(i32, i32)>,
    /// -T ROW,COL: text read from stdin, drawn at that position.
    pub text: Option<(i32, i32, String)>,
    /// -v count; any positive value shows the debug overlay.
    pub verbose: u8,
}

impl Default for Style {
    fn default() -> Self {
        Self {
            base: 1,
            colors: [2, 3, 10, 11],
            colors_explicit: false,
            leaves: vec!["&".into()],
            leaves_explicit: false,
            species: Species::Bonsai,
            season: Season::Summer,
            palette: None,
            gradient: false,
            pot_color: None,
            message: None,
            geometry: None,
            text: None,
            verbose: 0,
        }
    }
}

impl Style {
    /// Leaf glyphs follow species and season unless -c named them.
    pub fn settle_leaves(&mut self) {
        if self.leaves_explicit {
            return;
        }
        self.leaves = vec![leaf_glyph(self.species, self.season).into()];
    }

    fn truecolor(&self) -> Option<Palette> {
        if let Some(p) = self.palette {
            return Some(p);
        }
        if self.colors_explicit && !self.gradient {
            return None;
        }
        implied_palette(self.species, self.season).or_else(|| {
            self.gradient.then(|| {
                palette([34, 130, 52], [130, 225, 120], [92, 64, 51], [155, 115, 82])
            })
        })
    }
}

/// One animation frame: wind sway and falling leaves or snow.
#[derive(Clone, Copy)]
pub struct Anim {
    pub frame: u64,
    pub seed: u64,
    pub wind: bool,
    pub falling: bool,
}

/// Strip terminal escape sequences and other controls from user text
/// before it reaches the screen. Message and stdin text are data,
/// not terminal commands: CSI, OSC, and string sequences go whole,
/// bidi overrides go too, newlines and tabs stay.
fn sanitize(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\x1b' => match chars.next() {
                Some('[') => {
                    // CSI: parameters and intermediates, then a final.
                    for c in chars.by_ref() {
                        if ('\x40'..='\x7e').contains(&c) {
                            break;
                        }
                    }
                }
                Some(']' | 'P' | 'X' | '^' | '_') => {
                    // OSC and string sequences end at BEL or ST.
                    let mut prev = '\0';
                    for c in chars.by_ref() {
                        if c == '\x07' || (prev == '\x1b' && c == '\\') {
                            break;
                        }
                        prev = c;
                    }
                }
                Some(_) => {
                    // Other escapes: intermediates, then a final.
                    while chars
                        .peek()
                        .is_some_and(|c| ('\x20'..='\x2f').contains(c))
                    {
                        chars.next();
                    }
                    chars.next();
                }
                None => {}
            },
            '\u{9b}' => {
                for c in chars.by_ref() {
                    if ('\x40'..='\x7e').contains(&c) {
                        break;
                    }
                }
            }
            '\u{9d}' => {
                for c in chars.by_ref() {
                    if c == '\x07' || c == '\u{9c}' {
                        break;
                    }
                }
            }
            '\n' | '\t' => out.push(c),
            c if c.is_control()
                || matches!(c, '\u{202a}'..='\u{202e}'
                    | '\u{2066}'..='\u{2069}'
                    | '\u{200e}' | '\u{200f}' | '\u{61c}') => {}
            c => out.push(c),
        }
    }
    out
}

#[derive(Default)]
struct Label {
    x: i32,
    y: i32,
    w: i32,
    h: i32,
}

fn wrap(text: &str, limit: i32) -> Vec<String> {
    let mut lines = Vec::new();
    for paragraph in text.lines() {
        let mut line = String::new();
        let mut used = 0;
        for word in paragraph.split_whitespace() {
            if used != 0 {
                if used + 1 + columns(word) > limit {
                    lines.push(core::mem::take(&mut line));
                    used = 0;
                } else {
                    line.push(' ');
                    used += 1;
                }
            }
            for mut c in word.chars() {
                if c.is_control() || width(c) > limit {
                    c = '?';
                }
                let n = width(c);
                if used + n > limit {
                    lines.push(core::mem::take(&mut line));
                    used = 0;
                }
                line.push(c);
                used += n;
            }
        }
        lines.push(line);
    }
    if lines.is_empty() {
        lines.push(String::new());
    }
    lines
}

pub fn push_uint(out: &mut String, mut n: u64) {
    let mut buf = [0u8; 20];
    let mut i = buf.len();
    loop {
        i -= 1;
        buf[i] = b'0' + (n % 10) as u8;
        n /= 10;
        if n == 0 { break; }
    }
    out.push_str(unsafe { core::str::from_utf8_unchecked(&buf[i..]) });
}

pub fn push_int(out: &mut String, mut n: i64) {
    if n < 0 { out.push('-'); n = -n; }
    let mut buf = [0u8; 20];
    let mut i = buf.len();
    loop {
        i -= 1;
        buf[i] = b'0' + (n % 10) as u8;
        n /= 10;
        if n == 0 { break; }
    }
    // SAFETY: buf[i..] is ASCII digits.
    out.push_str(unsafe { core::str::from_utf8_unchecked(&buf[i..]) });
}

fn at(out: &mut String, x: i32, y: i32) {
    out.push_str("\x1b[");
    push_int(out, i64::from(y.saturating_add(1)));
    out.push(';');
    push_int(out, i64::from(x.saturating_add(1)));
    out.push('H');
}

/// Push ASCII text clipped to the right edge; writing past it would wrap
/// onto the next row and corrupt the frame.
fn push_clipped(out: &mut Canvas, text: &str, x: i32, cols: i32) {
    let room = cols.saturating_sub(x);
    if room > 0 {
        out.push_str(&text[..text.len().min(room as usize)]);
    }
}

fn paint(out: &mut String, color: u8, bold: bool) {
    out.push_str(if bold { "\x1b[1;38;5;" } else { "\x1b[22;38;5;" });
    push_int(out, i64::from(color));
    out.push('m');
}

fn paint_rgb(out: &mut String, rgb: Rgb, bold: bool) {
    out.push_str(if bold { "\x1b[1;38;2;" } else { "\x1b[22;38;2;" });
    push_int(out, i64::from(rgb[0]));
    out.push(';');
    push_int(out, i64::from(rgb[1]));
    out.push(';');
    push_int(out, i64::from(rgb[2]));
    out.push('m');
}

fn mix(a: Rgb, b: Rgb, t_num: i32, t_den: i32) -> Rgb {
    let t = t_num.clamp(0, t_den.max(1));
    let den = t_den.max(1);
    let mut rgb = [0; 3];
    for i in 0..3 {
        rgb[i] = (i32::from(a[i]) + (i32::from(b[i]) - i32::from(a[i])) * t / den) as u8;
    }
    rgb
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Paint {
    Reset,
    C256(u8, bool),
    Rgb(Rgb, bool),
}

impl Paint {
    fn emit(self, out: &mut String) {
        match self {
            Paint::Reset => out.push_str("\x1b[0m"),
            Paint::C256(color, bold) => paint(out, color, bold),
            Paint::Rgb(rgb, bold) => paint_rgb(out, rgb, bold),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Cell {
    /// Empty is a blank cell, or the tail of a wide glyph.
    glyph: String,
    paint: Paint,
    tail: bool,
}

impl Default for Cell {
    fn default() -> Self {
        Self { glyph: String::new(), paint: Paint::Reset, tail: false }
    }
}

/// A frame under construction: the exact byte stream a full redraw
/// writes, plus the cell grid it lands on. Animation frames diff
/// the grid against the previous one and write only changed cells,
/// so a huge terminal no longer costs a full frame twelve times a
/// second. The full stream is unchanged, classic output included.
struct Canvas {
    out: String,
    cols: i32,
    rows: i32,
    x: i32,
    y: i32,
    paint: Paint,
    grid: Option<Vec<Cell>>,
}

impl Canvas {
    fn new(cols: i32, rows: i32) -> Self {
        let cells = i64::from(cols) * i64::from(rows);
        Self {
            out: String::with_capacity(8192),
            cols,
            rows,
            x: 0,
            y: 0,
            paint: Paint::Reset,
            grid: (cells > 0 && cells <= 1_000_000)
                .then(|| vec![Cell::default(); cells as usize]),
        }
    }

    /// Byte stream only, no grid: single live steps and the overlay.
    fn detached(cols: i32, rows: i32) -> Self {
        Self { grid: None, ..Self::new(cols, rows) }
    }

    fn raw(&mut self, text: &str) {
        if text == "\x1b[0m" {
            self.paint = Paint::Reset;
        }
        self.out.push_str(text);
    }

    fn at(&mut self, x: i32, y: i32) {
        at(&mut self.out, x, y);
        self.x = x;
        self.y = y;
    }

    fn paint(&mut self, color: u8, bold: bool) {
        self.paint = Paint::C256(color, bold);
        paint(&mut self.out, color, bold);
    }

    fn paint_rgb(&mut self, rgb: Rgb, bold: bool) {
        self.paint = Paint::Rgb(rgb, bold);
        paint_rgb(&mut self.out, rgb, bold);
    }

    fn set_paint(&mut self, paint: Paint) {
        self.paint = paint;
        paint.emit(&mut self.out);
    }

    fn push(&mut self, c: char) {
        self.out.push(c);
        self.write_char(c);
    }

    fn push_str(&mut self, text: &str) {
        self.out.push_str(text);
        for c in text.chars() {
            self.write_char(c);
        }
    }

    fn push_int(&mut self, n: i64) {
        let mut text = String::new();
        push_int(&mut text, n);
        self.push_str(&text);
    }

    fn write_char(&mut self, c: char) {
        let n = width(c);
        if let Some(grid) = &mut self.grid {
            if n == 0 {
                // Combining mark: part of the previous cell.
                if self.x > 0 && self.y >= 0 && self.y < self.rows {
                    let index = (self.y * self.cols + self.x - 1) as usize;
                    if index < grid.len() {
                        grid[index].glyph.push(c);
                    }
                }
                return;
            }
            if self.x >= 0 && self.x < self.cols && self.y >= 0 && self.y < self.rows {
                let index = (self.y * self.cols + self.x) as usize;
                grid[index] = Cell {
                    glyph: c.to_string(),
                    paint: self.paint,
                    tail: false,
                };
                for tail in 1..n {
                    if self.x + tail < self.cols {
                        grid[index + tail as usize] = Cell {
                            glyph: String::new(),
                            paint: self.paint,
                            tail: true,
                        };
                    }
                }
            }
        }
        self.x += n;
    }
}

/// Write only the cells that differ between two grids, grouped into
/// runs of one paint per row.
fn diff_grids(out: &mut String, prev: &[Cell], next: &[Cell], cols: i32, rows: i32) {
    let mut changed = vec![false; next.len()];
    for (i, (before, after)) in prev.iter().zip(next).enumerate() {
        if before != after {
            changed[i] = true;
            // A wide glyph and its tail redraw together.
            if (after.tail || before.tail) && i > 0 {
                changed[i - 1] = true;
            }
            if (columns(&after.glyph) > 1 || columns(&before.glyph) > 1)
                && i + 1 < changed.len()
            {
                changed[i + 1] = true;
            }
        }
    }
    for y in 0..rows {
        let mut x = 0;
        while x < cols {
            let index = (y * cols + x) as usize;
            if !changed[index] || next[index].tail {
                x += 1;
                continue;
            }
            at(out, x, y);
            let mut current = None;
            while x < cols {
                let index = (y * cols + x) as usize;
                if !changed[index] || next[index].tail {
                    break;
                }
                let cell = &next[index];
                if current != Some(cell.paint) {
                    cell.paint.emit(out);
                    current = Some(cell.paint);
                }
                if cell.glyph.is_empty() {
                    out.push(' ');
                    x += 1;
                } else {
                    out.push_str(&cell.glyph);
                    x += columns(&cell.glyph).max(1);
                }
            }
        }
    }
}

fn label(out: &mut Canvas, text: &str, cols: i32, rows: i32) -> Label {
    if cols < 5 || rows < 3 {
        return Label::default();
    }
    let text = sanitize(text);
    let mut lines = wrap(&text, ((cols - 4) / 4).max(1));
    let inner = lines.iter().map(|s| columns(s)).max().unwrap().max(1);
    let w = inner + 4;
    let h = (lines.len() as i32 + 2).min(rows);
    let x = (cols * 7 / 10 - 2).min(cols - w);
    let y = (rows * 7 / 10 - 1).min(rows - h);
    if lines.len() > (h - 2) as usize {
        let last = &mut lines[(h - 3) as usize];
        let mark = if inner >= 3 { "..." } else { "." };
        let mut free = inner - columns(last);
        while free < mark.len() as i32 {
            free += width(last.pop().unwrap());
        }
        last.extend(core::iter::repeat_n(' ', free as usize - mark.len()));
        last.push_str(mark);
    }
    let mut border = String::with_capacity(w as usize);
    border.push('+');
    border.extend(core::iter::repeat_n('-', (w - 2) as usize));
    border.push('+');
    out.paint(8, true);
    out.at(x, y);
    out.push_str(&border);
    for (i, line) in lines.iter().take((h - 2) as usize).enumerate() {
        out.at(x, y + 1 + i as i32);
        out.push_str("| ");
        out.raw("\x1b[0m");
        out.push_str(line);
        out.paint(8, true);
        for _ in 0..(inner - columns(line) + 1) {
            out.push(' ');
        }
        out.push('|');
    }
    out.at(x, y + h - 1);
    out.push_str(&border);
    Label { x, y, w, h }
}

/// Draw the pot; return (root row, trunk center column).
fn pot(out: &mut Canvas, style: &Style, cols: i32, rows: i32) -> (i32, i32) {
    let (edge, rim, bowl): (_, _, &[&str]) = match style.base {
        1 => (
            ":",
            "___________",
            &[
                r" \                           /",
                r"  \_________________________/",
                "  (_)                     (_)",
            ],
        ),
        2 => ("(", "---", &[" (           )", "  (_________)"]),
        3 => (
            "|",
            "___________",
            &["|                             |", "|_____________________________|"],
        ),
        4 => (
            ":",
            "_____",
            &[
                r" \               /",
                r"  \             /",
                r"   \___________/",
                "   (_)       (_)",
            ],
        ),
        5 => (":", "_____________", &[r" \_______________________________/ "]),
        _ => {
            return match style.geometry {
                Some((row, col)) => (row.saturating_sub(1), col),
                None => (rows - 1, cols / 2),
            };
        }
    };
    let width = rim.len() as i32 * 2 + 9;
    let height = bowl.len() as i32 + 1;
    let (top, x) = match style.geometry {
        Some((row, col)) => (row, col),
        None => {
            // A short terminal gets the tree, not a pot with a
            // one-row tree flattened on top of it.
            if cols < width || rows <= height + 2 {
                return (rows - 1, cols / 2);
            }
            (rows - height, cols / 2 - width / 2)
        }
    };
    let bold = matches!(style.base, 1 | 3 | 4 | 5);
    let snow = style.season == Season::Winter;
    if top < rows && x < cols {
        out.at(x, top);
    }
    let mut rim_x = x;
    for (part, text) in [
        (0, edge),
        (1, rim),
        (2, r"./~~~\."),
        (1, rim),
        (0, if bold { ":" } else { ")" }),
    ] {
        if top < rows && rim_x < cols {
            // Rim, soil, and edge each get their own color in
            // truecolor; the classic 256-color pot is untouched.
            match part {
                // Snow settles on the rim and soil in winter.
                1 | 2 if snow => out.paint_rgb([240, 248, 255], bold),
                0 => match (style.pot_color, style.truecolor()) {
                    (Some(rgb), _) => out.paint_rgb(rgb, bold),
                    (None, Some(p)) => out.paint_rgb(p.wood_dark, bold),
                    (None, None) => out.paint(8, bold),
                },
                1 => match (style.pot_color, style.truecolor()) {
                    (Some(rgb), _) => out.paint_rgb(rgb, bold),
                    (None, Some(p)) => out.paint_rgb(p.wood_light, bold),
                    (None, None) => out.paint(style.colors[2], bold),
                },
                _ => match (style.pot_color, style.truecolor()) {
                    // Soil is earth, not pot-colored.
                    (Some(_), _) => out.paint_rgb([92, 64, 51], bold),
                    (None, Some(p)) => out.paint_rgb(p.wood_dark, bold),
                    (None, None) => out.paint(style.colors[3], bold),
                },
            }
            push_clipped(out, text, rim_x, cols);
        }
        rim_x = rim_x.saturating_add(text.len() as i32);
    }
    for (i, row) in bowl.iter().enumerate() {
        let y = top.saturating_add(1 + i as i32);
        if y >= rows {
            break;
        }
        if x < cols {
            out.at(x, y);
            // Classic pots inherit the rim edge color, byte for byte.
            if let Some(rgb) = style.pot_color {
                out.paint_rgb(rgb, bold);
            } else if let Some(p) = style.truecolor() {
                out.paint_rgb(p.wood_dark, bold);
            }
            push_clipped(out, row, x, cols);
        }
    }
    (top.saturating_sub(1), x.saturating_add(width / 2))
}

fn draw_text(out: &mut Canvas, style: &Style, cols: i32, rows: i32) {
    let Some((row, col, text)) = &style.text else { return };
    let text = sanitize(text);
    out.paint(8, false);
    for (i, line) in text.lines().enumerate() {
        let y = row.saturating_add(i as i32);
        if y >= rows {
            break;
        }
        if *col >= cols {
            continue;
        }
        out.at(*col, y);
        let mut used = *col;
        for c in line.chars() {
            let c = if c.is_control() { '?' } else { c };
            let n = width(c);
            if used + n > cols {
                break;
            }
            out.push(c);
            used += n;
        }
    }
}

fn verbose_canvas(out: &mut Canvas, cols: i32, rows: i32, shown: usize, total: usize) {
    if cols < 30 || rows < 3 {
        return;
    }
    out.paint(8, false);
    out.at(5, 2);
    out.push_str("maxX: ");
    out.push_int(i64::from(cols));
    out.push_str(", maxY: ");
    out.push_int(i64::from(rows));
    if rows < 5 {
        return;
    }
    out.at(5, 4);
    out.push_str("steps: ");
    out.push_int(shown as i64);
    out.push('/');
    out.push_int(total as i64);
}

pub fn verbose_overlay(out: &mut String, cols: i32, rows: i32, shown: usize, total: usize) {
    let mut canvas = Canvas::detached(cols, rows);
    verbose_canvas(&mut canvas, cols, rows, shown, total);
    out.push_str(&canvas.out);
}

pub struct View<'a> {
    style: &'a Style,
    cols: i32,
    rows: i32,
    center: i32,
    root: i32,
    radius: i32,
    height: i32,
    label: Label,
    anim: Option<Anim>,
    /// Grid of the last frame written, for animation diffs.
    prev_grid: Option<Vec<Cell>>,
}

impl<'a> View<'a> {
    pub fn redraw(
        out: &mut String,
        style: &'a Style,
        size: (u16, u16),
        trace: &[Step],
        shown: usize,
        anim: Option<Anim>,
    ) -> Self {
        let (cols, rows) = (i32::from(size.0.max(1)), i32::from(size.1.max(1)));
        let mut canvas = Canvas::new(cols, rows);
        canvas.raw("\x1b[0m\x1b[2J");
        let (root, center) = pot(&mut canvas, style, cols, rows);
        draw_text(&mut canvas, style, cols, rows);
        let label = style
            .message
            .as_deref()
            .map(|s| label(&mut canvas, s, cols, rows))
            .unwrap_or_default();
        let mut radius = 1;
        let mut height = 1;
        for s in trace {
            radius = radius.max(s.x.abs() + 2);
            height = height.max(s.y);
        }
        let mut view = Self {
            style,
            cols,
            rows,
            center,
            root,
            radius,
            height,
            label,
            anim,
            prev_grid: None,
        };
        view.paint_frame(&mut canvas, trace, shown, anim);
        out.push_str(&canvas.out);
        view.prev_grid = canvas.grid;
        view
    }

    /// Animation frame: same picture as redraw, but only the cells
    /// that changed since the previous frame go to the terminal.
    pub fn redraw_diff(
        &mut self,
        out: &mut String,
        trace: &[Step],
        shown: usize,
        anim: Option<Anim>,
    ) {
        self.anim = anim;
        let mut canvas = Canvas::new(self.cols, self.rows);
        canvas.raw("\x1b[0m\x1b[2J");
        pot(&mut canvas, self.style, self.cols, self.rows);
        draw_text(&mut canvas, self.style, self.cols, self.rows);
        if let Some(message) = self.style.message.as_deref() {
            label(&mut canvas, message, self.cols, self.rows);
        }
        self.paint_frame(&mut canvas, trace, shown, anim);
        match (&self.prev_grid, &canvas.grid) {
            (Some(prev), Some(next)) if prev.len() == next.len() => {
                diff_grids(out, prev, next, self.cols, self.rows);
            }
            _ => out.push_str(&canvas.out),
        }
        self.prev_grid = canvas.grid;
    }

    fn paint_frame(
        &self,
        canvas: &mut Canvas,
        trace: &[Step],
        shown: usize,
        anim: Option<Anim>,
    ) {
        for step in &trace[..shown] {
            self.step_canvas(canvas, step);
        }
        if let Some(anim) = anim.filter(|a| a.falling) {
            self.falling(canvas, anim);
        }
        if self.style.verbose > 0 {
            verbose_canvas(canvas, self.cols, self.rows, shown, trace.len());
        }
    }

    /// Falling leaves, petals, or snow, deterministic in seed and
    /// frame. Glyph and color follow the tree: explicit -c leaves
    /// and -k colors included, palette and season otherwise.
    fn falling(&self, out: &mut Canvas, anim: Anim) {
        let paint = match self.style.truecolor() {
            Some(p) => Paint::Rgb(p.leaf_light, false),
            None => Paint::C256(self.style.colors[2], false),
        };
        let count = (self.cols / 4).clamp(1, 40).min(self.cols.max(1));
        for i in 0..count {
            let glyph = if self.style.leaves_explicit {
                self.style.leaves[i as usize % self.style.leaves.len()].as_str()
            } else {
                leaf_glyph(self.style.species, self.style.season)
            };
            let mut z = anim.seed ^ (i as u64).wrapping_mul(0x9e3779b97f4a7c15);
            z = (z ^ (z >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
            let phase = (z >> 21) % self.rows.max(1) as u64;
            let speed = 1 + (z >> 42) % 2;
            // One row per two frames, or per frame for fast leaves.
            let total = phase + anim.frame * speed / 2;
            let y = (total % self.rows.max(1) as u64) as i32;
            let cycle = total / self.rows.max(1) as u64;
            // A fresh column each time a leaf wraps to the top, and
            // a slow drift on the way down, so nothing teleports
            // sideways mid-fall.
            let mut h = z ^ cycle.wrapping_mul(0xd6e8feb86659fd93);
            h = (h ^ (h >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
            let base = (h % self.cols.max(1) as u64) as i32;
            let drift = [0, 1, 1, 0, -1, -1][((y / 3 + i) % 6) as usize];
            let room = (self.cols - columns(glyph)).max(0);
            let x = (base + drift).rem_euclid(self.cols.max(1)).min(room);
            // Leaves fall behind the message frame, not over it.
            let l = &self.label;
            if y >= l.y && y < l.y + l.h && x + columns(glyph) > l.x && x < l.x + l.w {
                continue;
            }
            out.at(x, y);
            out.set_paint(paint);
            out.push_str(glyph);
        }
    }

    fn sway(&self, step: &Step) -> i32 {
        // Wind moves the top of the crown, not the trunk.
        match self.anim {
            Some(anim) if anim.wind && step.y > self.height * 2 / 3 => {
                [0, 1, 1, 0, -1, -1]
                    [((anim.frame / 2 + (step.y / 3) as u64) % 6) as usize]
            }
            _ => 0,
        }
    }

    pub fn step(&self, out: &mut String, step: &Step) {
        let mut canvas = Canvas::detached(self.cols, self.rows);
        self.step_canvas(&mut canvas, step);
        out.push_str(&canvas.out);
    }

    fn step_canvas(&self, out: &mut Canvas, step: &Step) {
        // Winter: bare branches, snow resting on a few of them.
        if self.style.season == Season::Winter
            && self.style.species != Species::Pine
            && let Mark::Leaf(index) = step.mark
            && index % 7 != 0
        {
            return;
        }
        let (glyph, wood) = match step.mark {
            Mark::Wood(shape) => (shape, true),
            Mark::Leaf(index) => (
                self.style.leaves[index as usize % self.style.leaves.len()].as_str(),
                false,
            ),
        };
        let half = self.center.min(self.cols.saturating_sub(self.center)).max(1);
        let mut x = self
            .center
            .saturating_add(step.x * half.min(self.radius) / self.radius)
            + if wood { 0 } else { self.sway(step) };
        let root = self.root.max(0);
        // On a short terminal, round the compression so the crown
        // spreads over the rows there are instead of flattening
        // into the root row. Normal sizes keep the classic mapping.
        let y = if root <= 8 && self.height > root {
            root - (step.y * root * 2 + self.height) / (2 * self.height)
        } else {
            root - step.y * root.min(self.height) / self.height
        };
        if y < 0 || y >= self.rows {
            return;
        }
        let l = &self.label;
        let mut moving = true;
        for c in glyph.chars() {
            let n = width(c);
            if x.saturating_add(n) > self.cols {
                break;
            }
            if x < 0 {
                x += n;
                continue;
            }
            if y >= l.y && y < l.y + l.h && x < l.x + l.w && x + n > l.x {
                moving = true;
            } else if n > 0 || !moving {
                if moving {
                    out.at(x, y);
                    match self.style.truecolor() {
                        Some(p) => {
                            let (dark, light) = if wood {
                                (p.wood_dark, p.wood_light)
                            } else {
                                (p.leaf_dark, p.leaf_light)
                            };
                            let rgb = if self.style.gradient {
                                // Gradient climbs the tree; light leaves
                                // sit further along it.
                                let t = step.y + if step.light { self.height / 3 } else { 0 };
                                mix(dark, light, t, self.height.max(1))
                            } else if step.light {
                                light
                            } else {
                                dark
                            };
                            out.paint_rgb(rgb, wood && step.light);
                        }
                        None => out.paint(
                            self.style.colors[wood as usize + 2 * step.light as usize],
                            wood && step.light,
                        ),
                    }
                    moving = false;
                }
                out.push(c);
            }
            x += n;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tree::{grow, Shape};

    #[test]
    fn words_blank_lines_and_wide_text() {
        assert_eq!(
            wrap("one    two\r\n\n盆栽", 3),
            ["one", "two", "", "盆", "栽"]
        );
        assert_eq!(wrap("abcdef", 2), ["ab", "cd", "ef"]);
    }

    #[test]
    fn geometry_text_and_verbose_render() {
        let mut trace = Vec::new();
        grow(42, 5, 32, Shape::default(), &mut trace);
        let style = Style {
            geometry: Some((10, 5)),
            text: Some((1, 2, "hello\nworld".into())),
            verbose: 1,
            ..Style::default()
        };
        let mut out = String::new();
        View::redraw(&mut out, &style, (80, 24), &trace, trace.len(), None);
        assert!(out.contains("hello") && out.contains("world"));
        assert!(out.contains("maxX: 80, maxY: 24"));
        assert!(out.contains("./~~~"));
    }

    #[test]
    fn extreme_geometry_and_text_stay_clipped() {
        let mut trace = Vec::new();
        grow(42, 5, 32, Shape::default(), &mut trace);
        for geometry in [(i32::MAX, i32::MAX), (100, 200), (23, 70), (0, 0)] {
            let style = Style {
                geometry: Some(geometry),
                text: Some((i32::MAX, i32::MAX, "hi\nbye".into())),
                verbose: 1,
                ..Style::default()
            };
            let mut out = String::new();
            View::redraw(&mut out, &style, (80, 24), &trace, trace.len(), None);
            assert!(!out.contains("[-"), "{geometry:?}: {out:?}");
            assert!(!out.contains("214748"), "{geometry:?}");
            for coord in out.split("\x1b[").skip(1) {
                if let Some((row, rest)) = coord.split_once(';') {
                    if let Some((col, _)) = rest.split_once('H') {
                        if let (Ok(row), Ok(col)) = (row.parse::<i32>(), col.parse::<i32>()) {
                            assert!((1..=24).contains(&row) && (1..=80).contains(&col),
                                "{geometry:?} -> {row};{col}");
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn species_seasons_pots_and_gradients_render() {
        let mut trace = Vec::new();
        grow(
            42,
            5,
            32,
            Shape { species: Species::Sakura, ..Shape::default() },
            &mut trace,
        );
        let mut style = Style {
            species: Species::Sakura,
            season: Season::Spring,
            gradient: true,
            base: 3,
            pot_color: pot_color("terracotta"),
            ..Style::default()
        };
        style.settle_leaves();
        let mut out = String::new();
        View::redraw(&mut out, &style, (80, 24), &trace, trace.len(), None);
        assert!(out.contains("✿"), "sakura petals");
        assert!(out.contains("38;2;"), "truecolor gradient");
        assert!(out.contains("38;2;176;96;66"), "terracotta pot");
        // Every pot shape draws, and winter is mostly bare.
        for base in 0..=5 {
            let style = Style { base, ..Style::default() };
            let mut out = String::new();
            View::redraw(&mut out, &style, (80, 24), &trace, trace.len(), None);
            assert_eq!(out.contains("./~~~"), base != 0, "base {base}");
        }
        let mut winter = Style { season: Season::Winter, ..Style::default() };
        winter.settle_leaves();
        let mut out = String::new();
        View::redraw(&mut out, &winter, (80, 24), &trace, trace.len(), None);
        assert!(out.contains("❄"));
        assert!(out.matches('❄').count() < trace.len() / 4, "bare branches");
        assert!(out.contains("38;2;240;248;255"), "snow on the pot");
        // Classic summer bonsai stays 256-color.
        let mut out = String::new();
        View::redraw(&mut out, &Style::default(), (80, 24), &trace, trace.len(), None);
        assert!(!out.contains("38;2;"));
    }

    #[test]
    fn animation_frames_move_and_stay_deterministic() {
        let mut trace = Vec::new();
        grow(42, 5, 32, Shape::default(), &mut trace);
        let style = Style::default();
        let frame = |n: u64| {
            let mut out = String::new();
            View::redraw(
                &mut out,
                &style,
                (80, 24),
                &trace,
                trace.len(),
                Some(Anim { frame: n, seed: 42, wind: true, falling: true }),
            );
            out
        };
        assert_eq!(frame(10), frame(10));
        assert_ne!(frame(10), frame(14));
    }

    #[test]
    fn escape_sequences_in_text_never_reach_the_terminal() {
        let mut trace = Vec::new();
        grow(42, 5, 32, Shape::default(), &mut trace);
        let style = Style {
            message: Some("hi\x1b[31mRED\x1b]8;;http://x\x07link\x1b]8;;\x07".into()),
            text: Some((1, 2, "a\x1b[2Jb\u{202e}c".into())),
            ..Style::default()
        };
        let mut out = String::new();
        View::redraw(&mut out, &style, (80, 24), &trace, trace.len(), None);
        assert!(out.contains("hiREDlink"), "{out:?}");
        assert!(!out.contains("[31m") && !out.contains("]8;;"));
        assert!(out.contains("abc"));
        assert_eq!(sanitize("x\x1b[31my\x07z"), "xyz");
    }

    #[test]
    fn falling_follows_leaves_colors_palette_and_season() {
        let mut trace = Vec::new();
        grow(42, 5, 32, Shape::default(), &mut trace);
        let frame = |style: &Style| {
            let mut out = String::new();
            View::redraw(
                &mut out,
                style,
                (80, 24),
                &trace,
                trace.len(),
                Some(Anim { frame: 10, seed: 42, wind: false, falling: true }),
            );
            out
        };
        // Explicit -c glyph and -k light-leaf color, in 256 colors.
        let style = Style {
            leaves: vec!["*".into()],
            leaves_explicit: true,
            colors: [1, 2, 3, 4],
            colors_explicit: true,
            ..Style::default()
        };
        let out = frame(&style);
        assert!(out.contains("\x1b[22;38;5;3m*"), "falling -k color");
        // A palette colors the falling leaves too.
        let style = Style {
            palette: named_palette("neon"),
            gradient: true,
            ..Style::default()
        };
        assert!(frame(&style).contains("38;2;120;255;220"));
        // Pine in autumn drops needles, sakura in summer is green.
        let mut pine = Style {
            species: Species::Pine,
            season: Season::Autumn,
            ..Style::default()
        };
        pine.settle_leaves();
        assert_eq!(pine.leaves, ["♣"]);
        let mut summer = Style {
            species: Species::Sakura,
            season: Season::Summer,
            ..Style::default()
        };
        summer.settle_leaves();
        assert_eq!(summer.leaves, ["&"]);
        let render = |style: &Style| {
            let mut out = String::new();
            View::redraw(&mut out, style, (80, 24), &trace, trace.len(), None);
            out
        };
        let mut pine_summer = Style {
            species: Species::Pine,
            season: Season::Summer,
            ..Style::default()
        };
        pine_summer.settle_leaves();
        assert_ne!(render(&pine), render(&pine_summer));
        let sakura_spring = Style {
            species: Species::Sakura,
            season: Season::Spring,
            leaves: vec!["✿".into()],
            ..Style::default()
        };
        assert_ne!(render(&summer), render(&sakura_spring));
    }

    #[test]
    fn falling_leaves_stay_behind_the_message_frame() {
        let mut trace = Vec::new();
        grow(42, 5, 32, Shape::default(), &mut trace);
        let style = Style {
            message: Some("hello there friend".into()),
            leaves: vec!["*".into()],
            leaves_explicit: true,
            ..Style::default()
        };
        for frame_no in 0..60 {
            let mut out = String::new();
            let view = View::redraw(
                &mut out,
                &style,
                (80, 24),
                &trace,
                trace.len(),
                Some(Anim { frame: frame_no, seed: 7, wind: false, falling: true }),
            );
            let grid = view.prev_grid.as_ref().unwrap();
            let l = &view.label;
            for y in l.y..l.y + l.h {
                for x in l.x..l.x + l.w {
                    assert_ne!(
                        grid[(y * 80 + x) as usize].glyph, "*",
                        "frame {frame_no} at {x},{y}"
                    );
                }
            }
        }
    }

    #[test]
    fn square_pot_edges_line_up_and_short_terminal_keeps_the_tree() {
        let mut trace = Vec::new();
        grow(42, 5, 32, Shape::default(), &mut trace);
        let style = Style { base: 3, ..Style::default() };
        let mut out = String::new();
        View::redraw(&mut out, &style, (80, 24), &trace, trace.len(), None);
        let side = alloc::format!("|{}|", " ".repeat(29));
        let bottom = alloc::format!("|{}|", "_".repeat(29));
        assert!(out.contains(&side) && out.contains(&bottom));
        // Six rows: no pot, and the crown spreads over the rows.
        let mut out = String::new();
        View::redraw(&mut out, &Style::default(), (80, 6), &trace, trace.len(), None);
        assert!(!out.contains("./~~~"));
        let rows: std::collections::HashSet<i32> = out
            .split("\x1b[")
            .filter_map(|part| part.split_once(';'))
            .filter_map(|(row, _)| row.parse().ok())
            .collect();
        assert!(rows.len() >= 5, "{rows:?}");
    }

    #[test]
    fn animation_diff_writes_only_changed_cells() {
        let mut trace = Vec::new();
        grow(42, 5, 32, Shape::default(), &mut trace);
        let style = Style::default();
        let anim = |frame| Some(Anim { frame, seed: 42, wind: true, falling: true });
        let mut full = String::new();
        let mut view = View::redraw(&mut full, &style, (200, 50), &trace, trace.len(), anim(10));
        let mut diff = String::new();
        view.redraw_diff(&mut diff, &trace, trace.len(), anim(11));
        assert!(!diff.contains("\x1b[2J"));
        assert!(
            diff.len() * 4 < full.len(),
            "diff {} bytes, full {} bytes",
            diff.len(),
            full.len()
        );
        // The diff lands on exactly the grid a full redraw makes.
        let mut fresh = String::new();
        let fresh_view =
            View::redraw(&mut fresh, &style, (200, 50), &trace, trace.len(), anim(11));
        assert_eq!(view.prev_grid, fresh_view.prev_grid);
        // An unchanged frame diffs to nothing.
        let mut none = String::new();
        view.redraw_diff(&mut none, &trace, trace.len(), anim(11));
        assert!(none.is_empty(), "{none:?}");
    }

    #[test]
    fn replay_matches_live_even_when_the_message_covers_a_branch() {
        let mut trace = Vec::new();
        grow(42, 5, 32, Shape::default(), &mut trace);
        let style = Style {
            message: Some("one two".into()),
            ..Style::default()
        };
        for size in [(1, 1), (5, 3), (20, 8), (80, 24), (u16::MAX, u16::MAX)] {
            let mut live = String::new();
            let view = View::redraw(&mut live, &style, size, &trace, 1, None);
            for s in &trace[1..] {
                view.step(&mut live, s);
            }
            let mut full = String::new();
            View::redraw(&mut full, &style, size, &trace, trace.len(), None);
            assert_eq!(full, live);
            assert!(!full.contains("[0;"));
            assert_eq!(full.contains("./~~~"), size.0 >= 31 && size.1 > 6);
        }
    }
}

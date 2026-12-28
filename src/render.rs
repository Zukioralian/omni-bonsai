use crate::tree::{Mark, Step};
use alloc::{string::String, vec, vec::Vec};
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

pub struct Style {
    pub base: u8,
    pub colors: [u8; 4],
    pub leaves: Vec<String>,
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
            leaves: vec!["&".into()],
            message: None,
            geometry: None,
            text: None,
            verbose: 0,
        }
    }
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
fn push_clipped(out: &mut String, text: &str, x: i32, cols: i32) {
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

fn label(out: &mut String, text: &str, cols: i32, rows: i32) -> Label {
    if cols < 5 || rows < 3 {
        return Label::default();
    }
    let mut lines = wrap(text, ((cols - 4) / 4).max(1));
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
    paint(out, 8, true);
    at(out, x, y);
    out.push_str(&border);
    for (i, line) in lines.iter().take((h - 2) as usize).enumerate() {
        at(out, x, y + 1 + i as i32);
        out.push_str("| \x1b[0m");
        out.push_str(line);
        paint(out, 8, true);
        out.extend(core::iter::repeat_n(
            ' ',
            (inner - columns(line) + 1) as usize,
        ));
        out.push('|');
    }
    at(out, x, y + h - 1);
    out.push_str(&border);
    Label { x, y, w, h }
}

/// Draw the pot; return (root row, trunk center column).
fn pot(out: &mut String, style: &Style, cols: i32, rows: i32) -> (i32, i32) {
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
            if cols < width || rows <= height {
                return (rows - 1, cols / 2);
            }
            (rows - height, cols / 2 - width / 2)
        }
    };
    let bold = style.base == 1;
    if top < rows && x < cols {
        at(out, x, top);
    }
    let mut rim_x = x;
    for (color, text) in [
        (8, edge),
        (style.colors[2], rim),
        (style.colors[3], r"./~~~\."),
        (style.colors[2], rim),
        (8, if bold { ":" } else { ")" }),
    ] {
        if top < rows && rim_x < cols {
            paint(out, color, bold);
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
            at(out, x, y);
            push_clipped(out, row, x, cols);
        }
    }
    (top.saturating_sub(1), x.saturating_add(width / 2))
}

fn draw_text(out: &mut String, style: &Style, cols: i32, rows: i32) {
    let Some((row, col, text)) = &style.text else { return };
    paint(out, 8, false);
    for (i, line) in text.lines().enumerate() {
        let y = row.saturating_add(i as i32);
        if y >= rows {
            break;
        }
        if *col >= cols {
            continue;
        }
        at(out, *col, y);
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

pub fn verbose_overlay(out: &mut String, cols: i32, rows: i32, shown: usize, total: usize) {
    if cols < 30 || rows < 3 {
        return;
    }
    paint(out, 8, false);
    at(out, 5, 2);
    out.push_str("maxX: ");
    push_int(out, i64::from(cols));
    out.push_str(", maxY: ");
    push_int(out, i64::from(rows));
    if rows < 5 {
        return;
    }
    at(out, 5, 4);
    out.push_str("steps: ");
    push_int(out, shown as i64);
    out.push('/');
    push_int(out, total as i64);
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
}

impl<'a> View<'a> {
    pub fn redraw(
        out: &mut String,
        style: &'a Style,
        size: (u16, u16),
        trace: &[Step],
        shown: usize,
    ) -> Self {
        let (cols, rows) = (i32::from(size.0.max(1)), i32::from(size.1.max(1)));
        out.push_str("\x1b[0m\x1b[2J");
        let (root, center) = pot(out, style, cols, rows);
        draw_text(out, style, cols, rows);
        let label = style
            .message
            .as_deref()
            .map(|s| label(out, s, cols, rows))
            .unwrap_or_default();
        let mut radius = 1;
        let mut height = 1;
        for s in trace {
            radius = radius.max(s.x.abs() + 2);
            height = height.max(s.y);
        }
        let view = Self {
            style,
            cols,
            rows,
            center,
            root,
            radius,
            height,
            label,
        };
        for step in &trace[..shown] {
            view.step(out, step);
        }
        if style.verbose > 0 {
            verbose_overlay(out, cols, rows, shown, trace.len());
        }
        view
    }

    pub fn step(&self, out: &mut String, step: &Step) {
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
            .saturating_add(step.x * half.min(self.radius) / self.radius);
        let root = self.root.max(0);
        let y = root - step.y * root.min(self.height) / self.height;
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
                    at(out, x, y);
                    paint(
                        out,
                        self.style.colors[wood as usize + 2 * step.light as usize],
                        wood && step.light,
                    );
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
    use crate::tree::grow;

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
        grow(42, 5, 32, &mut trace);
        let style = Style {
            geometry: Some((10, 5)),
            text: Some((1, 2, "hello\nworld".into())),
            verbose: 1,
            ..Style::default()
        };
        let mut out = String::new();
        View::redraw(&mut out, &style, (80, 24), &trace, trace.len());
        assert!(out.contains("hello") && out.contains("world"));
        assert!(out.contains("maxX: 80, maxY: 24"));
        assert!(out.contains("./~~~"));
    }

    #[test]
    fn extreme_geometry_and_text_stay_clipped() {
        let mut trace = Vec::new();
        grow(42, 5, 32, &mut trace);
        for geometry in [(i32::MAX, i32::MAX), (100, 200), (23, 70), (0, 0)] {
            let style = Style {
                geometry: Some(geometry),
                text: Some((i32::MAX, i32::MAX, "hi\nbye".into())),
                verbose: 1,
                ..Style::default()
            };
            let mut out = String::new();
            View::redraw(&mut out, &style, (80, 24), &trace, trace.len());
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
    fn replay_matches_live_even_when_the_message_covers_a_branch() {
        let mut trace = Vec::new();
        grow(42, 5, 32, &mut trace);
        let style = Style {
            message: Some("one two".into()),
            ..Style::default()
        };
        for size in [(1, 1), (5, 3), (20, 8), (80, 24), (u16::MAX, u16::MAX)] {
            let mut live = String::new();
            let view = View::redraw(&mut live, &style, size, &trace, 1);
            for s in &trace[1..] {
                view.step(&mut live, s);
            }
            let mut full = String::new();
            View::redraw(&mut full, &style, size, &trace, trace.len());
            assert_eq!(full, live);
            assert!(!full.contains("[0;"));
            assert_eq!(full.contains("./~~~"), size.0 >= 31 && size.1 > 4);
        }
    }
}

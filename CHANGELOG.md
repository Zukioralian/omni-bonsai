# Changelog

## 0.2.1 - 2026-12-31

The project has a new name: zenbonsai, formerly omni-bonsai. The
package, the binary, and the repository all use the new name now.
The config file moved with it, to `$XDG_CONFIG_HOME/zenbonsai/config`
or `~/.config/zenbonsai/config`, and to
`%APPDATA%\zenbonsai\config` on Windows. Move your old config over
by hand, the old path is not read anymore. Flags, seeds, and the
save file work as before.

## 0.2.0

Species: sakura, pine, maple, and willow next to the classic bonsai,
selected with `--species`. Each species grows differently: pine pads
are wide and flat, willow branches arc down with hanging strands,
maple crowns run wider.

Seasons with `--season`: spring, summer, autumn, and winter. Every
season looks different for every species: sakura is pink in spring
and green in summer, pine needles turn golden in autumn. Winter
draws bare branches, snow resting on them, and snow on the pot.

Animation with `--animate`, `--wind`, and `--falling`: the crown
sways, leaves, petals, or snow fall. Frames run on the clock, not
on growth ticks, and write only the cells that changed. Falling
leaves take the glyph from `-c` and the color from `-k`, a palette,
or the season, and fall behind the message frame. Animation is
opt-in. Without it the program still wakes up zero times at rest.
`-p` prints the finished tree still in a terminal and in a pipe
alike. Ctrl+Z suspends the program and gives the terminal back
until `fg`; an outside SIGTSTP does the same.

Truecolor gradients with `--gradient` and named palettes through
`--palette`. The last of `--palette` and `-k` wins. `--no-palette`
returns to 256 colors, `--no-gradient` keeps the palette flat.

Shape through `--height`, `--crown`, and `--lean`. New pots square,
tall, and shallow through `--pot` or `-b 3` to `-b 5`, with
`--pot-color` by name or `#rrggbb`.

Config file with `--config`, read from the first existing file in
the usual config directories, with no fallback to the current
directory. Comments, a BOM, `no-live` style keys, and empty `save=`
and `load=` work; errors name the file and the line, and help and
version work with a broken config. Presets with `--preset`; the
classic preset resets the whole look to the 0.1.0 tree. Long options
can be abbreviated when unambiguous and turned back off with
`--no-live`, `--no-animate`, and friends. `--no-screensaver` undoes
the whole screensaver bundle. An explicit seed wins over a loaded
one, and load and save errors exit nonzero. Escape sequences in the
message and in stdin text are stripped before drawing. Debug builds
compile.

The classic tree is unchanged: the same seed grows the same tree as
in 0.1.0, and every original flag keeps its meaning.

## 0.1.0

First release. A Rust rewrite of cbonsai with the same flags: live
growth, screensaver mode, framed messages, save and load, seeds,
multiplier and life, leaf strings, 256 colors, wide and round pots.

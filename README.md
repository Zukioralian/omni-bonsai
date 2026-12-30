[Русский](README.ru.md)

# omni-bonsai

![omni-bonsai](docs/images/banner.svg)

A bonsai tree grows in your terminal, branch by branch, in a pot. A
Rust rewrite of [cbonsai](https://gitlab.com/jallbrit/cbonsai) with
the same flags: live growth, screensaver mode, messages in a frame,
save and load, the lot.

Version 0.2.0 adds tree species, seasons, truecolor gradients,
animation, pot shapes, a config file, and presets. The classic tree
is unchanged: the same seed grows the same tree as in 0.1.0.

The original binary is 31.5 KiB. This one is 106 KiB, 90 KiB with
the nightly build-std profile in `build-small.sh`. First frame comes up
in 1.75 ms against 5.50 ms for the original, and at rest it wakes up
zero times in two seconds where the original wakes twenty. Animation
is opt-in, so the idle behavior stays.

## Usage

```bash
omni-bonsai              # grow a tree, q to quit
omni-bonsai -l           # live, step by step
omni-bonsai -S           # screensaver, any key exits
omni-bonsai -m "hello"   # message in a frame
omni-bonsai -s 42        # seed
omni-bonsai -p           # print the finished tree and exit
omni-bonsai -h           # all flags
```

Species and seasons:

```bash
omni-bonsai --species=sakura --season=spring --animate
omni-bonsai --species=pine --season=winter --falling
omni-bonsai --species=maple --season=autumn --gradient
omni-bonsai --species=willow --wind
omni-bonsai --preset=sakura-spring
```

Species are bonsai, sakura, pine, maple, and willow. Seasons are
spring, summer, autumn, and winter, and every season looks different
for every species: sakura is pink in spring and green in summer,
pine needles turn golden in autumn. Winter draws bare branches with
snow on the pot. `--animate` adds wind sway and falling leaves,
petals, or snow. `--wind` and `--falling` enable each half on its
own. Falling leaves take the glyph from `-c` and the color from
`-k`, a palette, or the season, and fall behind the message frame.
Animation frames write only the cells that changed, so a huge
terminal stays cheap. `-p` prints the finished tree still, with or
without `--animate`, in a terminal and in a pipe alike. Ctrl+Z
suspends the program and gives the terminal back until `fg`.

Shape and pot:

```bash
omni-bonsai --height=150 --crown=80 --lean=4
omni-bonsai --pot=square --pot-color=terracotta
omni-bonsai --palette=neon --gradient
```

`--height` and `--crown` take 50 to 200 percent, `--lean` takes -10
to 10. Pots are none, wide, round, square, tall, and shallow, also
reachable through `-b 0` to `-b 5`. Pot colors are terracotta,
black, white, blue, green, gray, brown, or a `#rrggbb` value.
Palettes are sakura, autumn, pine, willow, neon, pastel, sunset,
ocean, matrix, and mono. A palette or `--gradient` switches leaf and
wood colors to truecolor. The last of `--palette` and `-k` wins, so
`-k` after a palette brings back 256 colors. `--no-palette` and
`--palette=none` do the same. `--no-gradient` keeps the palette and
drops the gradient for flat colors.

Presets are classic, sakura-spring, pine-winter, maple-autumn,
willow, neon, pastel, and mono. A preset is a starting point. Options
after it override it. The classic preset resets species, season,
palette, colors, leaves, pot, shape, and animation to the 0.1.0
tree, whatever came before it.

Long options may be abbreviated when the prefix is unambiguous:
`--anim` is `--animate`. Boolean long options take `=true` and
`=false`, and `--no-screensaver` undoes the whole screensaver
bundle except the parts switched on by hand. An explicit `-s` seed
wins over the seed in a loaded progress file. Load and save errors
exit nonzero.

## Config

`--config PATH` reads `key=value` lines. Without it, the program
reads the first existing file of
`$XDG_CONFIG_HOME/omni-bonsai/config` and
`~/.config/omni-bonsai/config`, or `%APPDATA%\omni-bonsai\config` on
Windows. Without HOME there is no fallback to the current
directory. Keys match long option names, `no-live` and friends work
as keys too, and `save=` or `load=` with nothing after the `=` mean
the default cache file. Booleans take `true` or `false`. A `#` after
a space starts a comment, except on `message` lines, which take the
rest of the line as written, spaces included. Errors name the file
and the line. The command line wins over the file. Help and version
work even when the config file is broken.

```ini
species=sakura
season=spring
animate=true
pot=round
pot-color=#b06042
```

## Build

```bash
cargo build --release
./build-small.sh   # nightly build-std, plus a UPX-packed copy
```

no_std, one dependency: `libc`. Linux and Windows.

MIT.

Russian version: [README.ru.md](README.ru.md)

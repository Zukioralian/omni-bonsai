[Русский](README.ru.md)

# omni-bonsai

![omni-bonsai](docs/images/banner.svg)

A bonsai tree grows in your terminal, branch by branch, in a pot. A
Rust rewrite of [cbonsai](https://gitlab.com/jallbrit/cbonsai) with
the same flags: live growth, screensaver mode, messages in a frame,
save and load, the lot.

The original binary is 31.5 KiB. This one is 50 KiB, 34 KiB packed
with UPX. First frame comes up in 1.75 ms against 5.50 ms for the
original, and at rest it wakes up zero times in two seconds where the
original wakes twenty. Same seed gives the same tree every run, just
not the same tree the original grows from that seed.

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

## Install

The install script asks how to install it, where to put it, and whether to add the `bonsai` alias:

```sh
curl -fsSL https://raw.githubusercontent.com/Zukioralian/omni-bonsai/main/install.sh | sh
```

On Windows:

```powershell
irm https://raw.githubusercontent.com/Zukioralian/omni-bonsai/main/install.ps1 | iex
```

With Cargo:

```sh
cargo install omni-bonsai
```

Homebrew:

```sh
brew install Zukioralian/tap/omni-bonsai
```

mise:

```sh
mise use -g github:Zukioralian/omni-bonsai
```

Ready-made archives are on the [releases page](https://github.com/Zukioralian/omni-bonsai/releases).

From source:

```sh
git clone https://github.com/Zukioralian/omni-bonsai
cd omni-bonsai
cargo build --release
```


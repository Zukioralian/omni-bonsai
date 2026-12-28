[English](README.md)

# omni-bonsai

![omni-bonsai](docs/images/banner.svg)

В терминале растет бонсай, ветка за веткой, в горшке. Переписал
[cbonsai](https://gitlab.com/jallbrit/cbonsai) на Rust и оставил те же
флаги: живой рост, режим скринсейвера, сообщение в рамке, сохранение и
загрузка, в общем все, что было.

Оригинал весит 31.5 КиБ. Этот - 50 КиБ, а с UPX 34 КиБ. Первый кадр
появляется за 1.75 мс против 5.50 мс у оригинала, а в покое процесс
ни разу не просыпается за две секунды, оригинал за то же время
просыпается двадцать раз. С одним сидом дерево всегда получается одно
и то же, только не то, что из этого сида растит оригинал.

## Использование

```bash
omni-bonsai              # вырастить дерево, выход по q
omni-bonsai -l           # живой рост, шаг за шагом
omni-bonsai -S           # скринсейвер, выход по любой клавише
omni-bonsai -m "hello"   # сообщение в рамке
omni-bonsai -s 42        # сид
omni-bonsai -p           # напечатать готовое дерево и выйти
omni-bonsai -h           # все флаги
```

## Установка

Скрипт установки спросит способ, папку и нужен ли алиас `bonsai`:

```sh
curl -fsSL https://raw.githubusercontent.com/Zukioralian/omni-bonsai/main/install.sh | sh
```

На Windows:

```powershell
irm https://raw.githubusercontent.com/Zukioralian/omni-bonsai/main/install.ps1 | iex
```

Через Cargo:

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

Готовые архивы лежат на [странице релизов](https://github.com/Zukioralian/omni-bonsai/releases).

Из исходников:

```sh
git clone https://github.com/Zukioralian/omni-bonsai
cd omni-bonsai
cargo build --release
```


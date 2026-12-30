[English](README.md)

# omni-bonsai

![omni-bonsai](docs/images/banner.svg)

Бонсай растёт в терминале ветка за веткой, в горшке. Переписанный на
Rust [cbonsai](https://gitlab.com/jallbrit/cbonsai) с теми же
флагами: живой рост, режим скринсейвера, сообщения в рамке,
сохранение и загрузка.

Версия 0.2.0 добавляет виды деревьев, сезоны, truecolor-градиенты,
анимацию, формы горшков, конфиг-файл и пресеты. Классическое дерево
не изменилось: тот же seed даёт то же дерево, что и в 0.1.0.

Оригинальный бинарник весит 31,5 КиБ. Этот весит 106 КиБ, а с
nightly build-std из `build-small.sh` 90 КиБ. Первый кадр появляется
за 1,75 мс против 5,50 мс у оригинала, а в покое программа не
просыпается ни разу за две секунды, оригинал просыпается двадцать
раз. Анимация включается флагом, поэтому поведение в покое
сохраняется.

## Использование

```bash
omni-bonsai              # вырастить дерево, q для выхода
omni-bonsai -l           # живой рост по шагам
omni-bonsai -S           # скринсейвер, выход по любой клавише
omni-bonsai -m "hello"   # сообщение в рамке
omni-bonsai -s 42        # seed
omni-bonsai -p           # напечатать готовое дерево и выйти
omni-bonsai -h           # все флаги
```

Виды и сезоны:

```bash
omni-bonsai --species=sakura --season=spring --animate
omni-bonsai --species=pine --season=winter --falling
omni-bonsai --species=maple --season=autumn --gradient
omni-bonsai --species=willow --wind
omni-bonsai --preset=sakura-spring
```

Виды: bonsai, sakura, pine, maple и willow. Сезоны: spring, summer,
autumn и winter, и каждый сезон выглядит по-разному у каждого вида:
сакура розовая весной и зелёная летом, хвоя сосны золотится осенью.
Зимой ветви голые, на горшке снег. `--animate` добавляет качание от
ветра и падающие листья, лепестки или снег. `--wind` и `--falling`
включают каждую половину отдельно. Падающие листья берут глиф из
`-c`, а цвет из `-k`, палитры или сезона, и падают за рамкой
сообщения, а не поверх неё. Кадры анимации пишут только изменившиеся
ячейки, поэтому огромный терминал остаётся дешёвым. `-p` печатает
готовое дерево неподвижным, с `--animate` и без, в терминале и в
пайпе одинаково. Ctrl+Z приостанавливает программу и отдаёт
терминал до `fg`.

Форма и горшок:

```bash
omni-bonsai --height=150 --crown=80 --lean=4
omni-bonsai --pot=square --pot-color=terracotta
omni-bonsai --palette=neon --gradient
```

`--height` и `--crown` принимают от 50 до 200 процентов, `--lean`
от -10 до 10. Горшки: none, wide, round, square, tall и shallow,
они же через `-b 0` до `-b 5`. Цвета горшка: terracotta, black,
white, blue, green, gray, brown или значение `#rrggbb`. Палитры:
sakura, autumn, pine, willow, neon, pastel, sunset, ocean, matrix
и mono. Палитра или `--gradient` переводят цвета листьев и ствола в
truecolor. Последний из `--palette` и `-k` побеждает: `-k` после
палитры возвращает 256 цветов. `--no-palette` и `--palette=none`
делают то же самое. `--no-gradient` оставляет палитру и убирает
градиент, цвета становятся плоскими.

Пресеты: classic, sakura-spring, pine-winter, maple-autumn, willow,
neon, pastel и mono. Пресет задаёт начальную точку. Опции после него
его перекрывают. Пресет classic сбрасывает вид, сезон, палитру,
цвета, листья, горшок, форму и анимацию к дереву 0.1.0, что бы ни
было до него.

Длинные опции можно сокращать, когда префикс однозначный: `--anim`
это `--animate`. Булевы длинные опции принимают `=true` и `=false`, а
`--no-screensaver` отменяет весь бандл скринсейвера, кроме частей,
включённых вручную. Явный seed через `-s` важнее seed из загруженного
файла прогресса. Ошибки загрузки и сохранения дают ненулевой код
выхода.

## Конфиг

`--config PATH` читает строки `key=value`. Без него программа
читает первый существующий файл из
`$XDG_CONFIG_HOME/omni-bonsai/config` и
`~/.config/omni-bonsai/config`, а на Windows
`%APPDATA%\omni-bonsai\config`. Без HOME отката в текущую папку нет.
Ключи совпадают с именами длинных опций, `no-live` и подобные тоже
работают ключами, а `save=` и `load=` без значения означают
дефолтный файл кэша. Булевы значения: `true` или `false`. `#` после
пробела начинает комментарий, кроме строк `message`: там остаток
строки берётся как написан, с пробелами. Ошибки называют файл и
строку. Командная строка важнее файла. Справка и версия работают,
даже если конфиг битый.

```ini
species=sakura
season=spring
animate=true
pot=round
pot-color=#b06042
```

## Сборка

```bash
cargo build --release
./build-small.sh   # nightly build-std и копия, упакованная UPX
```

no_std, одна зависимость: `libc`. Linux и Windows.

MIT.

English version: [README.md](README.md)

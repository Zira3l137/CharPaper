[CharPaper](https://github.com/Zira3l137/CharPaper) › [Документация](README.md)

# Перевод, сборка и иконки

## Перевод панели

Английский встроен. Чтобы добавить язык:

1. Скопируйте [`crates/charpaper-ui/i18n/en-US/charpaper_ui.ftl`](https://github.com/Zira3l137/CharPaper/blob/main/crates/charpaper-ui/i18n/en-US/charpaper_ui.ftl)
   в `locales\<tag>\charpaper_ui.ftl` рядом с `charpaper.exe`, где `<tag>` — тег языка,
   например `de-DE`.
2. Переведите текст после каждого `=`. Имена перед ним оставьте как есть.
3. Перезапустите CharPaper и выберите язык в **Настройки → Интерфейс**.

Пропущенная строка показывается по-английски, так что даже недоделанный перевод работает.
Русский идёт вместе с приложением. Переводы приветствуются в виде pull request в
[`locales/`](https://github.com/Zira3l137/CharPaper/tree/main/locales).

## Сборка из исходников

Используйте [Rust](https://rustup.rs) 1.95 или новее. Версия Bevy из `Cargo.lock`
требует 1.95. На Windows установите инструменты сборки MSVC, которые предлагает rustup.

```
cargo run --locked -p charpaper -- --windowed
cargo build --locked --release -p charpaper
```

- Приложение ищет `characters` рядом с исполняемым файлом, так что под `cargo run` это
  `target\debug\characters`.
- Релизная сборка идёт долго. Везде, где можно, она жертвует временем сборки ради
  скорости.
- `--features diagnostics` добавляет опции для поиска проблем, такие как `--inspect`, а
  `--features profile` подключает приложение к профайлеру Tracy.

### Как вносить изменения

Используйте стабильный rustfmt. Общие настройки заданы в корневом `rustfmt.toml`.
Дополнительные параметры nightly, такие как `imports_granularity` и `group_imports`,
задавайте в локальной конфигурации редактора. Команда `cargo fmt --all` форматирует весь
workspace.

Эти проверки не требуют сборки Bevy. В команде Clippy укажите нужный крейт ядра.

```
cargo fmt --all --check
cargo test --locked -p charpaper-anim -p charpaper-bake -p charpaper-drivers -p charpaper-gaze -p charpaper-gltf -p charpaper-pack -p charpaper-suite
cargo clippy --locked --all-targets -p charpaper-suite
```

Используйте привычные для проекта имена, например suite, stage и look. Предпочитайте
конкретные типы и функции. Выносите общую логику, когда это позволяет хранить её в одном
месте. Крейтам ядра не нужен Bevy, а платформенный код обоев опирается на
`WallpaperBackend`.

Оформляйте форматирование и перемещение файлов отдельными коммитами. Если тест на регрессию
падает на предыдущем коммите, добавьте его вместе с исправлением. Укажите, какие проверки
вы выполнили и какие ещё предстоит выполнить.

### Карта крейтов

Код разбит так, чтобы часть, специфичная для Windows, оставалась маленькой, а рядом можно
было добавить другую систему:

| Крейт | Что делает |
|-------|--------------|
| `charpaper` | Исполняемый файл: запуск, командная строка, сохранение, темп кадров. |
| `charpaper-scene` | Всё, что рисуется: персонаж, окружение, камеры, эффекты. |
| `charpaper-ui` | Панель и оверлей производительности. |
| `charpaper-suite` | Читает папку пакета и suite.toml. Без движка внутри, так что быстро тестируется. |
| `charpaper-pack` | Читает и пишет [пак пакета](chr-format.md), `suite.chr`. |
| `charpaper-gltf` | Пишет glTF-файлы пакета из того, что аддон вычитывает из Blender, так же, как это сделал бы экспортёр Blender. |
| `charpaper-py` | Python-модуль аддона Blender, `charpaper_pack`: паки, запекание неба и glTF-файлы запакованного экспорта. |
| `charpaper-bake` | Делает файлы неба из панорамы. |
| `charpaper-anim` | Читает анимационные клипы и смешивает их в позы. |
| `charpaper-drivers` | Считает драйверы шейпкеев Blender. |
| `charpaper-gaze` | Вычисляет, куда смотрит персонаж и как шея, голова и глаза делят поворот. |
| `charpaper-audio` | Звук. |
| `charpaper-settings` | Что хранится в `state.toml`. |
| `charpaper-monitor` | Замеры для оверлея производительности. |
| `charpaper-wallpaper` | Что любая система должна предоставить, чтобы быть обоями. |
| `charpaper-windows` | Как это предоставляет Windows. |
| `charpaper-tray` | Значок приложения и его меню в области уведомлений. |
| `charpaper-update` | Скачивает и устанавливает обновления приложения. |

Аддон Blender лежит в [`tools/blender/charpaper_exporter`](https://github.com/Zira3l137/CharPaper/tree/main/tools/blender/charpaper_exporter).

### Python-модуль аддона

Аддон пакует пакеты и запекает небо через `charpaper_pack` — Python-модуль, написанный на
Rust, в [`crates/charpaper-py`](https://github.com/Zira3l137/CharPaper/tree/main/crates/charpaper-py), так что и то, и другое делает
собственный код приложения. Запакованный экспорт через него же пишет файлы модели, скинов,
окружений, камер и клипов, с помощью [`crates/charpaper-gltf`](https://github.com/Zira3l137/CharPaper/tree/main/crates/charpaper-gltf),
что гораздо быстрее экспортёра glTF в Blender. Он собирается как wheel через
[maturin](https://www.maturin.rs) версии 1.9.4 или новее:

```
pip install maturin
maturin build -m crates/charpaper-py/Cargo.toml --out dist
pip install dist/charpaper_pack-*.whl
python -m unittest discover crates/charpaper-py/tests
```

- Одного wheel на систему хватает для любого Blender начиная с 4.2, потому что он собран
  под стабильный ABI Python начиная с 3.11.
- Он собирается с профилем `wheel`: это релизный профиль, только паника превращается в
  исключение Python, а не закрывает Blender.
- [`charpaper_pack.pyi`](https://github.com/Zira3l137/CharPaper/blob/main/crates/charpaper-py/charpaper_pack.pyi) описывает всё,
  что предлагает модуль, — для редакторов и для чтения.
- Workflow Build делает и тестирует wheel для каждой платформы, на которой работает
  Blender, — линуксовый в контейнере manylinux_2_28, чтобы он работал на любой glibc, на
  которой работает Blender, — а `packaging/addon_zips.py` кладёт каждый в свой zip аддона.
- На Windows остальной workspace собирается без установленного Python. На Linux `cargo
  build` нужен Python 3.11 или новее, чтобы слинковать этот крейт.

### Работа над аддоном из клона репозитория

Слинкуйте папку аддона в пользовательские расширения Blender, чтобы Blender грузил его
прямо из клона и каждое изменение было видно после перезапуска. На Windows, из корня
репозитория, с закрытым Blender и без установленного из zip аддона:

```
cmd /c mklink /J "%APPDATA%\Blender Foundation\Blender\4.2\extensions\user_default\charpaper_exporter" tools\blender\charpaper_exporter
```

На Linux папка — `~/.config/blender/4.2/extensions/user_default/`, на macOS —
`~/Library/Application Support/Blender/4.2/extensions/user_default/`, а линкует её
`ln -s`. Затем включите *CharPaper Exporter* в *Edit > Preferences > Add-ons*.

Ссылка приносит только Python-файлы. Blender ставит `charpaper_pack` вместе с аддоном
только из zip, в котором лежит его wheel, так что поставьте модуль в собственный Python
Blender сами — и снова после каждого изменения `charpaper-py`, `charpaper-gltf` или
`charpaper-pack`:

```
maturin build -m crates/charpaper-py/Cargo.toml --out dist
"<blender>/4.2/python/bin/python" -m pip install --force-reinstall --no-deps dist/charpaper_pack-<version>-*.whl
```

- Сначала закройте Blender: на Windows он держит файл модуля открытым, и pip не может его
  заменить.
- Blender в Program Files требует для второй строки терминал от администратора.
- У каждой версии Blender свой Python и своя папка расширений: делайте и то, и другое для
  каждой, на которой тестируете.
- Панель показывает *Export unpacked*, когда Blender находит модуль, и пишет, что он не
  установлен, когда не находит.
- Модуль старше Python-файлов проваливает экспорт с *the charpaper_pack module at …
  doesn't match this add-on* и называет папку, откуда Blender его загрузил. Поставьте его
  заново.

### Сверка запакованного экспорта с экспортом Blender

Запакованный экспорт пишет модель, скины, окружения, камеры и клипы через `charpaper_pack`
вместо экспортёра glTF в Blender, и результат должен совпадать.
[`tools/blender/compare`](https://github.com/Zira3l137/CharPaper/tree/main/tools/blender/compare) это проверяет. Он собирает
тестового персонажа и экспортирует его обоими способами три раза: как есть, с *Deform bones
only* и с каждым вторым кадром. Затем сравнивает каждый файл модели, скина, окружения,
камеры и клипа между двумя вариантами, вершина за вершиной и кадр за кадром:

```
blender -b --factory-startup --python tools/blender/compare/run.py -- <work folder>
```

Python в Blender для этого нужен `charpaper_pack`, установленный, как
[описано выше](#работа-над-аддоном-из-клона-репозитория), либо запускайте скрипт с
[модулем bpy](https://pypi.org/project/bpy/) из PyPI в виртуальном окружении с этим wheel.
Это занимает около 20 секунд и печатает каждое найденное различие, если они есть. Запускайте
его после изменений в `charpaper-gltf`, `gltf_write.py`, `clips.py`, `isolate.py` или
`image_cache.py` и на каждой версии Blender, которую поддерживает аддон. Он также падает,
если экспорт оставляет данные в .blend.

[RELEASING.md](https://github.com/Zira3l137/CharPaper/blob/main/RELEASING.md) объясняет, как делаются версии и ночные сборки.

## Совместимость форматов файлов

Проверяйте экспорт в Blender с аддоном из того же выпуска, что и приложение.
Сообщая об ошибке ночной сборки или сборки для разработки, указывайте версии приложения
и аддона. У каждого формата файлов своя версия.

| Файл | Что поддерживается |
|---|---|
| `suite.toml` | Схема 2, включая старое поле `brightness` и именованные значения `background_blur`. Новый экспорт использует `sky_strength` и числовую степень размытия. |
| `suite.chr` | Формат пака 1. См. [устройство и ограничения пака](chr-format.md). |
| `.json` клипа | Формат клипа 1. |
| `state.toml` | Формат настроек 1 и старые файлы без версии. При открытии более новой версии сохранение отключается. |

Сохраняйте возможность читать уже экспортированные пакеты со схемой 2. Добавить
необязательное поле в ту же схему можно, если без него старый экспорт ведёт себя как
раньше. Обновляйте аддон, схему и тесты вместе. Для несовместимого изменения выберите
версию формата и опишите, как преобразовать готовый экспорт, в том числе без исходного
проекта Blender.

## Иконки панели

Панель рисует иконки собственным шрифтом,
[`crates/charpaper-ui/assets/icons.ttf`](https://github.com/Zira3l137/CharPaper/blob/main/crates/charpaper-ui/assets/icons.ttf), собранным из
SVG в [`resources/icons`](https://github.com/Zira3l137/CharPaper/tree/main/resources/icons). Чтобы добавить или поменять иконку:

1. Нарисуйте её линиями на сетке 24×24 толщиной 2 единицы, как остальные. Для строки
   `<svg>` вверху скопируйте её у любой другой иконки — она это и задаёт.
   `fill="currentColor"` ещё и заливает фигуру, а `stroke="none"` убирает её контур.
   Понимаются только `path`, `circle`, `rect`, `line` и `polyline`, без трансформаций.
2. Сохраните её в `resources/icons` под именем в нижнем регистре с подчёркиваниями,
   например `arrow_left.svg`. В Rust это тогда `Icon::ArrowLeft`.
3. Запустите скрипт, которому нужны два пакета Python:

   ```
   pip install fonttools skia-pathops
   python tools/icons.py
   ```

   Он пишет шрифт и `crates/charpaper-ui/src/icons/glyphs.rs` — имена иконок в Rust.
   Коммитьте оба вместе с SVG.

Показывайте иконки размером от 16 пикселей: мельче их линии расплываются.

## Сайт документации

Страницы в `docs/` — это ещё и [сайт документации](https://zira3l137.github.io/CharPaper/docs/ru/),
который собирается [mdBook](https://rust-lang.github.io/mdBook/) при каждом изменении
`docs/` в main. Пишите их как раньше; на GitHub они читаются так же.

- **Новую страницу** добавляйте и в `docs/SUMMARY.md` — это боковое меню сайта. Страницы,
  которой там нет, на сайте нет.
- **Картинки** кладите в `docs/images/<page>/` и ссылайтесь как обычно.
- **Ссылки за пределы `docs/`** — полные адреса GitHub: относительная работает на GitHub,
  но не на сайте.
- **Путь вверху страницы и ссылки внизу**, после `---`, — для GitHub: сайт их прячет. `---`
  в любом другом месте страницы остаётся.
- **Предпросмотр:** установите mdBook (`cargo install mdbook` или `mdbook.exe` из его
  релизов), затем `mdbook serve docs --open` из папки репозитория. Он перезагружается при
  сохранении.
- **Русская документация** лежит в `docs/ru/`, страница в страницу: те же имена файлов, те
  же заголовки в том же порядке и свой `SUMMARY.md`. Изменение английской страницы должно
  попасть и в её русскую пару; если не можете его написать, скажите об этом в pull
  request. Сайт собирает её в `docs/ru/`, а кнопки RU и EN в верхней панели переключают
  между парами. `mdbook serve docs/ru --open` показывает её предпросмотр, без собственных
  стилей сайта.

---

[Вся документация](README.md)

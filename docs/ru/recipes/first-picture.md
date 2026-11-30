[CharPaper](https://github.com/Zira3l137/CharPaper) › [Документация](../README.md) › [Создание персонажа](../making-a-character.md) › [Рецепты](../making-a-character.md#рецепты)

# Картинка, которую зритель видит первой

Преобразование вида, экспозицию, свечение, виньетку, зерно и цвет задаёте вы как автор.
Проще всего так: подкрутите их на вкладке **Вид** в приложении, пока сцена не будет
выглядеть как надо, а потом впишите те же числа в раздел `[post]` в suite.toml. Само
приложение в suite.toml никогда не пишет; то, что меняет зритель, хранится в его
собственном `state.toml`, а **Сбросить настройки** возвращает ваши значения.

Чтобы было ближе к вьюпорту Blender, выставьте `tonemapping` (**Преобразование вида** в
приложении) под ваш *View Transform*: `agx` для AgX, `blender_filmic` для Filmic. Без него
приложение использует `tony_mc_mapface`.

Солнечной сцене и комнате, освещённой лампой, нужна очень разная экспозиция. Дайте каждому
окружению свою через `exposure` в `[environments.<name>]`.

Аддон никогда не пишет `[post]`, так что это вписывается руками. [Схема](../suite-toml.md)
объясняет каждое поле прямо по ходу ввода.

```toml
[post]
tonemapping = "agx"
exposure = 0.0              # в стопах EV, + ярче
bloom = 0.1                 # 0 — выключено
bloom_threshold = 1.0       # насколько ярким должен быть свет, чтобы светиться, как у ноды Glare
chromatic_aberration = 0.0  # 0.005 — едва заметно

[post.vignette]
intensity = 0.3             # 0 — выключено
size = 1.0
falloff = 2.0
roundness = 1.0
color = [0.0, 0.0, 0.0]

[post.grain]
intensity = 0.04            # 0 — выключено, 0.1 — сильно
size = 1.5                  # в пикселях экрана
colored = false

[post.grading]
warmth = 0.0                # от -1 синего до 1 оранжевого
tint = 0.0                  # от -1 зелёного до 1 пурпурного
hue_deg = 0.0
saturation = 1.0
contrast = 1.0
midtones_range = [0.2, 0.7]
# [post.grading.shadows], [post.grading.midtones] и [post.grading.highlights] принимают
# saturation, contrast, gamma, gain и lift.

[post.lut]
name = "none"               # файл из luts/ без расширения
strength = 1.0
```

---

← [Цветокоррекция (LUT)](lut.md) · [Все рецепты](../making-a-character.md#рецепты)

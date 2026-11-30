[CharPaper](https://github.com/Zira3l137/CharPaper) › [Документация](../README.md) › [Создание персонажа](../making-a-character.md) › [Рецепты](../making-a-character.md#рецепты)

# Цветокоррекция (LUT)

Положите файлы `.cube`, в том виде, в каком их экспортируют Resolve, Photoshop и
большинство программ для грейдинга, в `luts/`. Они появятся в **Вид → Цвет → LUT**. Чтобы
один был включён с самого начала, укажите его в suite.toml:

```toml
[post.lut]
name = "teal-orange"
strength = 0.8
```

Коррекция применяется к готовой картинке, после всего, кроме зерна плёнки.

---

← [Звуки](sounds.md) · [Все рецепты](../making-a-character.md#рецепты) · [Картинка, которую зритель видит первой](first-picture.md) →

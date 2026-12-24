# Custom themes

A custom theme is a JSON file that starts from one of the built-in styles, Fluent or Liquid
Glass, and changes some of its values: the frosting and tint of the wallpaper behind the fences,
the Liquid Glass lens, the corners, the shadow, the fonts, the colours, and the halo or shadow
of text on the wallpaper. Sizes and layout (title bar height, icon spacing) stay as they are,
so a theme never moves or resizes a fence.

## The ready-made themes

Settings › 常规 › 外观 › 主题风格 shows a card for each built-in style, Fluent and Liquid Glass,
and for each of four ready-made themes; one click applies a card.

| Card | Name in `customTheme` | What it is |
|---|---|---|
| 纯色 | `builtin:solid` | A plate that covers the wallpaper: light in light mode, dark in dark mode. |
| 磨砂玻璃 | `builtin:frosted` | Liquid Glass with frosting; rounder corners with 「栅栏圆角」 at 「跟随主题」. |
| 暖色 | `builtin:warm` | Fluent in warm colours with an orange accent. |
| 夜蓝 | `builtin:midnight` | A dark blue plate with white text in both colour modes. |

They are theme files like any other and need no `themes` folder; their files are in the
repository under [`ui/themes`](../ui/themes), to read and to copy from.

## A theme of your own

1. Under the cards, open 「用主题文件自己做一个」. 打开主题文件夹 there opens the `themes` folder
   next to `config.json` (`%APPDATA%\PecoFence\themes`; the portable edition uses
   `config\themes` next to the program). When the folder is missing, the button makes it and
   puts one theme file in it, 我的主题 (named in the interface language): a copy of 暖色 to
   change. A file you delete does not come back.
2. Put a theme file there, or copy one and change it. Each `.json` file is one theme, and its
   file name is the name Settings lists.
3. Choose it in the list of that row. A click on a card goes back to that style or theme.
4. Its `cornerRadius` counts while 「栅栏圆角」, right under the cards, is at 「跟随主题」.

Up to 0.5.1 a new `themes` folder got three example themes (Frosted Glass, Warm, Rounded, named
in the interface language). The cards took their place: an example that is still as it was
written is listed only while it is the chosen theme, and a copy you changed is listed like any
theme of your own.

The fences change as soon as the chosen file is saved, so you can keep the file open in an
editor and try values. When the file cannot be read or has a mistake, the fences keep the
built-in style, and Settings shows what is wrong (the log has the same line).

From a terminal: `pecofence-cli settings set customTheme "My theme" --string` for a theme file,
`pecofence-cli settings set customTheme builtin:solid --string` for a ready-made theme, and
`pecofence-cli settings set customTheme null` to go back.

## The file

```json
{
  "base": "liquidGlass",
  "blur": 18,
  "refraction": 0.6,
  "rimLight": 1.3,
  "cornerRadius": 22,
  "light": { "tint": "#FFFFFF99", "luminosity": 0.35 },
  "dark": { "tint": "#1A1D24B3", "luminosity": 0.25 }
}
```

- `base` is required: `"fluent"` or `"liquidGlass"`.
- Keys at the top level apply in both colour modes. The same keys inside `"light"` or `"dark"`
  apply only in that mode and win over the top level. Fonts go at the top level only.
- Colours are `"#RRGGBB"` or `"#RRGGBBAA"`; the last pair is the opacity (`00` clear, `FF` solid).
- Every value is optional; anything left out keeps the base style's value. Values outside the
  range below are moved to its nearest end. An unknown key is an error, so a typo shows up in
  Settings instead of doing nothing.

### Wallpaper material

The wallpaper behind each fence is blurred and tinted with these values once, when the
wallpaper or the theme changes. Liquid Glass then bends the result through its lens.

| Key | Range | What it does |
|---|---|---|
| `blur` | 0 to 60 | Blur radius in DIPs. Fluent uses 30, Liquid Glass 0 (clear glass). |
| `tint` | colour | Colour laid over the wallpaper; its opacity is the strength. |
| `luminosity` | 0 to 1 | How far the wallpaper's brightness is pulled towards the tint's. |
| `chroma` | 0 to 1.5 | Colour saturation kept: 0 grey, 1 unchanged, above 1 stronger. |
| `noise` | 0 to 0.2 | Grain. |

### Liquid Glass lens

| Key | Range | What it does |
|---|---|---|
| `refraction` | 0 to 2 | Strength of the bending at the edges, as a multiple of the built-in one. |
| `rimLight` | 0 to 3 | Brightness of the lit rim, as a multiple of the built-in one. |

### Corners and shadow

| Key | Range | What it does |
|---|---|---|
| `cornerRadius` | 0 to 32 | Corner radius in DIPs; 0 gives square corners. Built in, Fluent uses 8 and Liquid Glass 16. It counts while Settings › 常规 › 外观 › 「栅栏圆角」 is at 「跟随主题」; at a size (8 px by default) every fence has that size, whatever the file says. |
| `shadowOpacity` | 0 to 1 | Darkness of the shadow at its edge (built in 0.16 light, 0.30 dark); 0 removes it. |
| `shadowBlur` | 0 to 24 | Softness of the shadow in DIPs (built in 8 Fluent, 12 Liquid Glass). |
| `shadowOffset` | 0 to 16 | How far the shadow falls below the fence, in DIPs (built in 4 Fluent, 5 Liquid Glass). |

### Fonts

| Key | Range | What it does |
|---|---|---|
| `labelFont` | font name | Item names, and all the text of the 列表 and 详细信息 rows. Built in, they use the font Windows gives desktop icons. |
| `labelFontSize` | 8 to 24 | Item name size in DIPs (Windows' default is 12), times Windows' text size setting (Settings › Accessibility › Text size). Settings › 图标名称字号 makes the names smaller or larger from there. The grid makes its rows taller or shorter to fit; 列表 and 详细信息 rows grow with larger text. |
| `labelFontWeight` | 100 to 900 | 400 regular, 600 semibold, 700 bold. |
| `titleFont` | font name | Fence titles and tabs (built in Segoe UI Variable). Each fence's 标题字号 option still picks the size. |
| `titleFontWeight` | 100 to 900 | Built in 600. Resting tabs in a left tab column stay regular. |

A font name is a family name, in English or in the font's own language, such as
`"Microsoft YaHei UI"`, `"微软雅黑"` or `"Georgia"`; for Segoe UI Variable write
`"Segoe UI Variable Text"`. A font that is not installed is an error, so a misspelt name shows
up in Settings. Text the font has no letters for (Chinese in a Latin font, for
example) is drawn in a fallback font. A font chosen in Settings › 常规 › 外观 › 字体 takes the
place of `labelFont` and `titleFont`; with 「默认」 there, the theme's fonts are used.

### Colours

`accent` replaces the Windows accent colour: selected items, the drop highlight and the tab
marker take it, with the opacity they normally have. Where the wallpaper makes a fence's text
change to the other colour mode's (dark mode over a bright wallpaper, light mode over a dark
one), the tab marker, a ticked check box, a smart fence's magnifier and a link take a darker
or lighter shade of the accent, so that they read beside that text. The other keys set one
colour each.

| Key | Where it shows |
|---|---|
| `glassLayerFill` | The layer over the wallpaper on every fence. With full opacity (`FF`) it is an opaque plate: a Fluent fence shows the wallpaper through its frosting, whatever the `tint`, until this layer covers it. |
| `solidFill` | The plate where no wallpaper shows: without a wallpaper picture, the 更厚实 opacity, a floating Liquid Glass fence. Also the ground of the cards in the corner (the update card, a tip, an undo card) and of the plain button 「在此显示文件夹…」 after a rectangle drawn on the desktop. A theme with light text sets a dark colour here, as the ready-made 夜蓝 does; where a file leaves it out and its text does not read on the colour mode's ground, a card takes the built-in text colours. |
| `layerFill` | The scrollbar track, and the fill of the plain button on a card. |
| `glassRimTop`, `glassRimBottom` | Fluent: the edge and its sheen, at the top and at the bottom. Liquid Glass lights its own rim (see `rimLight`). |
| `stroke` | The outline of a fence with no wallpaper behind it, and the lines in the details view. |
| `textPrimary` | Titles and item names. |
| `titleColor` | Fence titles and tabs, resting tabs too (built in, titles take `textPrimary` and resting tabs `textSecondary`). |
| `textSecondary` | Details, dates and other secondary text. |
| `textTertiary` | The item count and the text of an empty fence. |
| `controlStrong` | The scrollbar thumb. |
| `tabActiveFill` | The active tab. |
| `subtleHover`, `subtlePressed` | An item or button under the pointer, and while it is pressed. |
| `selectionFill`, `selectionStroke` | Selected items while the fence is the active window. |
| `selectionFillInactive`, `selectionStrokeInactive` | Selected items while another window is active. |
| `focusOuter`, `focusInner` | The keyboard focus ring. |
| `dropHighlight` | The wash while something is dragged over a fence. |

With 文字颜色 自动 the text follows the wallpaper behind each fence, in Liquid Glass, in Fluent
and on fully transparent fences: over a bright wallpaper it takes the theme's `light` text colours,
over a dark one the `dark` ones, whatever the colour mode (a Fluent fence keeps the colour mode's
own text until it would no longer read on the plate). The colours of the hover and pressed states,
of the inactive selection, the focus ring, the scrollbar and the active tab are taken from the same
mode as the text. So set these colours for both modes. 文字颜色 白色 and
黑色 take the theme's `dark` and `light` text colour for item names, and for the titles and tabs
of fences without a title colour of their own.

On a plate of middle brightness (over a photo wallpaper, with a tint, or with the 更透明 opacity)
`textSecondary` and `textTertiary` are drawn part of the way towards `textPrimary` where they
would be too faint to read there (under 4.5 : 1 and 3 : 1 against the plate). This holds for the
colours of a theme file too, and they stay quieter than the primary text. On a dark or a light
plate they show exactly as set.

A fence title or tab takes the first of these that is set: its own 标题颜色 (栅栏选项, anything
but 跟随主题), 文字颜色 白色 or 黑色, the theme's `titleColor`, the theme's `textPrimary`.

The per-fence options (opacity, tint, title colour) apply on top of the theme as they do on the
built-in styles.

### Text on the wallpaper

In Liquid Glass without a tint, and on a fully transparent fence, the names of files sit straight
on the wallpaper. Under icons they are white with the soft dark shadow Windows gives the names of its
desktop icons, whatever the wallpaper; a fence in the list or details view has dark text where that
reads on all of the wallpaper behind it, else the same white. The shadow is under all light text of a
fence, and dark text has nothing around it. A Liquid Glass theme with a `tint` has a plate of its
own: its text is light or dark as the plate needs, as in Fluent. A theme file can give its text an edge of its own
instead, a thin outline in a contrasting colour (the halo) and a soft shadow. With any of these
keys set for a text colour, all text of a fence in that colour has the halo unless
`textHaloWidth` is 0, and the built-in shadow is gone:

| Key | Range | What it does |
|---|---|---|
| `textHalo` | colour | The halo's colour and opacity (white at 55 % under dark text and black at 38 % under light text when left out). |
| `textHaloWidth` | 0 to 3 | Width of the halo in DIPs (0.75 when left out); 0 removes it. In the list and details views the halo is a copy one pixel below the text, which only 0 changes. |
| `textShadow` | colour | A soft shadow in this colour and opacity. |
| `textShadowBlur` | 0 to 8 | Softness of the shadow in DIPs (2 when left out); 0 gives a sharp copy. |
| `textShadowOffset` | 0 to 4 | How far the shadow falls below the text, in DIPs (1 when left out). |

These go with the text, not with the colour mode: the `light` values go with dark text and the
`dark` values with light text, as the text colours do over the wallpaper. Top-level values go
with both. This gives light text a weaker shadow than the built-in one and leaves dark text as it
is:

```json
{
  "base": "liquidGlass",
  "dark": { "textHaloWidth": 0, "textShadow": "#000000B3", "textShadowBlur": 1.5 }
}
```

## A Fluent example

暖色:

```json
{
  "base": "fluent",
  "accent": "#E8710A",
  "cornerRadius": 12,
  "light": {
    "tint": "#FFDDB8CC",
    "luminosity": 0.3,
    "glassLayerFill": "#FFEBD2B3",
    "textPrimary": "#3B2412",
    "textSecondary": "#6B4A2E",
    "tabActiveFill": "#FFFFFFCC",
    "stroke": "#B4642840"
  },
  "dark": {
    "tint": "#3A2414D9",
    "glassLayerFill": "#33200FB3",
    "textPrimary": "#FFF3E6",
    "textSecondary": "#F2DCC6",
    "tabActiveFill": "#FFE4C833"
  }
}
```

## An opaque plate

纯色 (feedback #234): the layer over the wallpaper is solid, with a thin edge.

```json
{
  "base": "fluent",
  "cornerRadius": 6,
  "shadowBlur": 10,
  "shadowOffset": 3,
  "light": {
    "glassLayerFill": "#F3F3F3FF",
    "glassRimTop": "#00000033",
    "glassRimBottom": "#00000033",
    "shadowOpacity": 0.22
  },
  "dark": {
    "glassLayerFill": "#202020FF",
    "glassRimTop": "#FFFFFF33",
    "glassRimBottom": "#FFFFFF33",
    "shadowOpacity": 0.45
  }
}
```

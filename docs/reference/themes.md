# Built-in Themes

- Status: Accepted
- Last updated: 2026-12-09

The thirty-six truecolor themes the app ships built in, alongside Terminal Dark ([FR-UI-08](../functional-requirements.md#fr-ui--layout-and-appearance)). Thirty-five come from permissively licensed terminal and editor themes; Star Trek TNG is an original LCARS-inspired adaptation (D-150). Twenty-four are dark and twelve are light, and the theme pickers list them in those two sections, **Dark Themes** and **Light Themes**, with Terminal Dark first among the dark ones (D-153). A theme is light when its background is: a test holds every theme's section to its background's WCAG luminance, above 0.5 for a light one.

## Where the themes come from

taskpaper-terminal shares its themes with terminal-notes and textual-items++ through [tui-themes](https://github.com/sazonovkirill/tui-themes) (D-156). Its [README](https://github.com/sazonovkirill/tui-themes#readme) is the one record of the themes: the file format, what each palette slot (the Background … Violet columns this document used to list) means, every theme's palette, origin and license, which origin color fills the less obvious slots and the Star Trek TNG research. This document keeps only what taskpaper-terminal does with them.

- `app/themes/themes.toml` is a copy of tui-themes' `themes.toml`, compiled into the app. Its first line names the tui-themes commit it came from. The theme pickers list its themes in the file's order.
- `bash app/scripts/sync-themes.sh [REV]` replaces the copy with tui-themes at `REV`, `main` when left out, and runs the theme tests; it needs `gh` signed in with access to tui-themes. The update is then an ordinary reviewed commit.
- A theme is added or changed in tui-themes, never in the copy.

The original twelve were chosen on 2026-10-04 (D-19), Star Trek TNG added on 2026-10-30 (D-150), and on 2026-11-15 (D-153) the thirteen themes of textual-items++ that tpt lacked and ten more well-known themes, chosen for popularity (Neovim's dotfyle rankings, VS Code installs, terminal theme catalogs), a permissive license and a look not already covered. Monokai Pro is left out as commercial; the classic Monokai is not.

## User themes

The app also lists the user's own themes (D-156). They are the `.toml` files in `$XDG_CONFIG_HOME/tui-themes/`, or `~/.config/tui-themes/` when that is unset or not absolute, each in tui-themes' format and checked by its rules, which terminal-notes and textual-items++ read too, so a theme written once shows in all three.

- The theme pickers list them after the built-in ones in their sections, by file name and then in each file's order, and `config.toml` names them by id like the built-in ones.
- A file that cannot be read or breaks the format is left out whole; a theme whose id a built-in theme or an earlier user theme has is left out alone. The status line names each, after `tui-themes:`, for a while, unless the settings file's own problems, reported after them, take its place; the app starts as usual.
- The files are read once, at startup.

## Names and roles

`config.toml` names each theme in lower case with hyphens and without accents or apostrophes, such as `terminal-dark`, `catppuccin-mocha`, `rose-pine-dawn` and `synthwave-84`. The theme picker lists them in the order of tui-themes' file: Terminal Dark and the dark themes under **Dark Themes**, then the light ones under **Light Themes**.

The roles of [the UI spec](../specs/ui.md#3-themes-fr-ui-0608) come from a palette's slots as follows: text and background as named; the palette's Accent is the primary color (projects, the focus and selection markers, keys in menus); Orange is the accent (the focus marker while editing, finder and prompt borders), as Textual's default accent is orange; Violet the headers; Blue the links; Muted the rule lines; Surface the current line; Green the start chips and Red the due and overdue chips and errors; Yellow the `@today` star and warnings; Red, Yellow, Green and Blue the four color tags (D-138), each made more vivid: given 1.4 times its Oklch chroma, as much of that as sRGB can show, at the same Oklch lightness and hue (D-155). Dim text (notes) is the text color mixed with 25% of the background; text on the current line and on row tints is the text color; a tag's row tint has the WCAG luminance of the background mixed with 15% of the tag's palette color, 25% on the focused row, so text reads on it as on that mix, but the palette color's own Oklch hue and chroma, as much as sRGB shows at that luminance, so the row shows the tag's color rather than a greyed shade of it (D-155).

Terminal Dark, the only 16-color theme (D-63), uses the terminal's ANSI colors, so it follows its palette, except for notes, row tints and the text on the band and tints (D-125): 16 colors have no grey between the default foreground, which many terminals draw as ANSI gray or white, and dark gray, which looks as dim as a done task, so notes take the 256-color grey 248 (D-37):

| Role | Terminal Dark |
|---|---|
| Text, background | the terminal's |
| Dim text | grey 248 (`#a8a8a8`) of the 256 colors |
| Primary, focus, selection | light blue |
| Accent | yellow |
| Current line | black |
| Text on the current line and row tints | grey 255 (`#eeeeee`) of the 256 colors, as the terminal's text is dark on a light palette (D-125) |
| Headers | light magenta |
| Rule lines | dark gray |
| Links | cyan |
| Red, yellow, green, blue color tags | red, yellow, green, blue |
| Start, due and overdue chips, errors | green, red, red, red |

Sixteen colors have no dim shades, and text is hard to read on their bright ones, so a color tag's row tint comes from the 256 colors' color cube, like the notes' grey: a dark shade of the tag's color, and the cube's next step brighter on the focused row (two steps for blue, whose first step is hardly brighter), so focus shows on a tinted row too (D-119). Red and blue take the cube's second-darkest shade, as grey 255 text still reads on their focused tints by at least 6:1; yellow and green keep the darkest, as their next step leaves text under 4:1 (D-155):

| Tag | Row tint | Focused row tint |
|---|---|---|
| Red | 88 (`#870000`) | 124 (`#af0000`) |
| Yellow | 58 (`#5f5f00`) | 100 (`#878700`) |
| Green | 22 (`#005f00`) | 28 (`#008700`) |
| Blue | 19 (`#0000af`) | 21 (`#0000ff`) |

On a truecolor terminal that reports its colors when asked, Terminal Dark keeps these roles but draws each in the RGB color the terminal reported for it, and the 256 colors as xterm defines them (`#hex` above), so it looks the same and fades like the truecolor themes ([the UI spec](../specs/ui.md#3-themes-fr-ui-0608), D-128).

## Notes for implementation

- The hex values assume a 24-bit-color terminal. [The UI spec](../specs/ui.md#3-themes-fr-ui-0608) uses them only when `COLORTERM` indicates truecolor; behavior in 16-color terminals follows N-UX-03 in [requirements.md](../requirements.md).
- Each origin's license requires keeping its copyright and permission notice, so the shipped binary's license notices list every origin tui-themes lists. Tokyo Night's and Tokyo Night Day's values come from an Apache-2.0 port, which also asks for its license text; Gruvbox states MIT in its README without a copyright line.
- The default theme is Terminal Dark (D-63). Without truecolor every theme, light ones included, is drawn as Terminal Dark.

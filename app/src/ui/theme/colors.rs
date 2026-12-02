//! The color themes: the colors each part of the screen is drawn in, the built-in themes and
//! which of them a terminal can show ([ui.md §3](../../../../docs/specs/ui.md#3-themes-fr-ui-0608),
//! FR-UI-06, FR-UI-08, N-UX-03). Hides the palettes and how the roles derive from them.

use std::ffi::OsStr;
use std::sync::OnceLock;

use ratatui::style::Color;

use super::TerminalColors;
use super::oklch::{Oklch, relative_luminance};
use crate::document::TagColor;

/// The colors of a theme, one per part of the screen (ui.md §3).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Theme {
    /// The screen behind everything.
    pub background: Color,
    /// Text in no color of its own.
    pub text: Color,
    /// Plain text blocks, slightly dimmed, less than done blocks (D-37, D-63).
    pub dim_text: Color,
    /// Projects, keys in menus and the bookmark icon (Textual's `$primary`).
    pub primary: Color,
    /// The focus marker while editing and the borders of finders and prompts (Textual's
    /// `$accent`, D-51, D-54).
    pub accent: Color,
    /// The marker of selected blocks, which is dimmed (D-51).
    pub selection: Color,
    /// The focus marker in navigate mode (D-30, D-51).
    pub focus: Color,
    /// The band behind the focused block's lines (D-39).
    pub current_line: Color,
    /// Text in no color of its own on the band and on tinted rows, so it reads on them whatever
    /// the terminal's own text color (D-125).
    pub band_text: Color,
    /// Sections and group headings (Textual's `$secondary`, D-49).
    pub headers: Color,
    /// Rule lines: under the breadcrumbs, between panes and dividers (D-33).
    pub rule: Color,
    /// Links (D-45).
    pub link: Color,
    /// Start date chips (D-46).
    pub start: Color,
    /// Due date chips (D-46).
    pub due: Color,
    /// Overdue date chips, which are also bold and reversed (D-46).
    pub overdue: Color,
    /// Errors, such as a failed save.
    pub error: Color,
    /// The four color tags: red, yellow, green and blue (FR-TAG-05, D-138).
    tags: [Color; 4],
    /// The row tints of the four color tags, plain and on the focused row (D-48, D-155).
    tints: [(Color, Color); 4],
}

impl Theme {
    /// The color of the color tag `color`.
    #[must_use]
    pub fn tag(&self, color: TagColor) -> Color {
        pick(self.tags, color)
    }

    /// The background a color tag gives its block's row: a dim shade of its color, a step
    /// brighter on the `focused` row (D-48, D-155).
    #[must_use]
    pub fn tint(&self, color: TagColor, focused: bool) -> Color {
        let (plain, bright) = pick(self.tints, color);
        if focused { bright } else { plain }
    }

    /// Warnings, such as a failed backup, and the `@star` star: the yellow tag's color.
    #[must_use]
    pub fn warning(&self) -> Color {
        self.tag(TagColor::Yellow)
    }

    /// No colors at all, for `NO_COLOR`: everything is drawn in the terminal's own colors, with
    /// only modifiers telling parts apart.
    const PLAIN: Self = Self {
        background: Color::Reset,
        text: Color::Reset,
        dim_text: Color::Reset,
        primary: Color::Reset,
        accent: Color::Reset,
        selection: Color::Reset,
        focus: Color::Reset,
        current_line: Color::Reset,
        band_text: Color::Reset,
        headers: Color::Reset,
        rule: Color::Reset,
        link: Color::Reset,
        start: Color::Reset,
        due: Color::Reset,
        overdue: Color::Reset,
        error: Color::Reset,
        tags: [Color::Reset; 4],
        tints: [(Color::Reset, Color::Reset); 4],
    };

    /// Terminal Dark: the terminal's 16 ANSI colors, so it follows the user's palette, and grey
    /// 248 of the 256 for notes, as 16 colors have no grey between the default foreground,
    /// which many terminals draw as ANSI gray or white, and dark gray, which looks as dim as a
    /// done block (D-37, D-63). Its row tints are dark shades of the tags' colors from the 256
    /// colors' color cube, as 16 colors have no dim shades and text is unreadable on the bright
    /// ones: the darkest for yellow and green, whose next step is too bright for text, and the
    /// next for red and blue, which stay readable a step brighter. The focused row's is the
    /// cube's next step brighter, two steps for blue, whose first step barely shows (D-48, D-119,
    /// D-155). Text on those and on the black band is grey 255, as the
    /// terminal's own text color is dark on a light palette (D-125).
    const fn terminal() -> Self {
        let tags = [Color::Red, Color::Yellow, Color::Green, Color::Blue];
        let tints = [
            (Color::Indexed(88), Color::Indexed(124)),
            (Color::Indexed(58), Color::Indexed(100)),
            (Color::Indexed(22), Color::Indexed(28)),
            (Color::Indexed(19), Color::Indexed(21)),
        ];
        let primary = Color::LightBlue;
        Self {
            background: Color::Reset,
            text: Color::Reset,
            dim_text: Color::Indexed(248),
            primary,
            accent: Color::Yellow,
            selection: primary,
            focus: primary,
            current_line: Color::Black,
            band_text: Color::Indexed(255),
            headers: Color::LightMagenta,
            rule: Color::DarkGray,
            link: Color::Cyan,
            start: Color::Green,
            due: Color::Red,
            overdue: Color::Red,
            error: Color::Red,
            tags,
            tints,
        }
    }
}

impl Theme {
    /// Terminal Dark, `self`, with every color the RGB color `terminal` draws it in, on the
    /// terminal's own background (D-128).
    fn resolved(self, terminal: &TerminalColors) -> Self {
        let resolve = |color| terminal.resolve(color);
        Self {
            background: terminal.background(),
            text: resolve(self.text),
            dim_text: resolve(self.dim_text),
            primary: resolve(self.primary),
            accent: resolve(self.accent),
            selection: resolve(self.selection),
            focus: resolve(self.focus),
            current_line: resolve(self.current_line),
            band_text: resolve(self.band_text),
            headers: resolve(self.headers),
            rule: resolve(self.rule),
            link: resolve(self.link),
            start: resolve(self.start),
            due: resolve(self.due),
            overdue: resolve(self.overdue),
            error: resolve(self.error),
            tags: self.tags.map(resolve),
            tints: self
                .tints
                .map(|(plain, focused)| (resolve(plain), resolve(focused))),
        }
    }
}

/// What `values`, one per tag in the order red, yellow, green, blue, holds for `color`.
fn pick<T>(values: [T; 4], color: TagColor) -> T {
    let [red, yellow, green, blue] = values;
    match color {
        TagColor::Red => red,
        TagColor::Yellow => yellow,
        TagColor::Green => green,
        TagColor::Blue => blue,
    }
}

/// How light a tag's row tint is: as light as the background with this much of the tag's color
/// mixed in, in percent, plain and on the focused row (D-48, D-155).
const TINT: (u32, u32) = (15, 25);

/// How many times its palette's chroma a tag's color has, so that tags stand out (D-155).
const VIVID: f64 = 1.4;

/// How much of the background plain text blocks mix into the text color, in percent (D-37).
const DIMMED: u32 = 25;

impl Theme {
    /// The theme of a truecolor palette, `base` its background, surface, text, muted and accent
    /// colors and `hues` its red, orange, yellow, green, blue and violet, each as `0xRRGGBB`: its
    /// accent as the primary color (projects and focus), orange as the accent, as Textual's
    /// default accent is orange, violet for headers, blue for links, the muted color for rules,
    /// its surface for the current line and red, yellow, green and blue, made more vivid, for the
    /// color tags ([reference/themes.md](../../../../docs/reference/themes.md#names-and-roles)).
    fn from_palette(base: [u32; 5], hues: [u32; 6]) -> Self {
        let rgb = Color::from_u32;
        let [background, surface, text, muted, accent] = base;
        let [red, orange, yellow, green, blue, violet] = hues;
        let tags = [red, yellow, green, blue];
        let tint = |tag: u32| {
            (
                rgb(tinted(background, tag, TINT.0)),
                rgb(tinted(background, tag, TINT.1)),
            )
        };
        Self {
            background: rgb(background),
            text: rgb(text),
            dim_text: rgb(mix(text, background, DIMMED)),
            primary: rgb(accent),
            accent: rgb(orange),
            selection: rgb(accent),
            focus: rgb(accent),
            current_line: rgb(surface),
            band_text: rgb(text),
            headers: rgb(violet),
            rule: rgb(muted),
            link: rgb(blue),
            start: rgb(green),
            due: rgb(red),
            overdue: rgb(red),
            error: rgb(red),
            tags: tags.map(|tag| rgb(vivid(tag))),
            tints: tags.map(tint),
        }
    }
}

/// `color` with [`VIVID`] times its chroma, as light and of the same hue (D-155).
fn vivid(color: u32) -> u32 {
    let color = Oklch::from_rgb(color);
    Oklch {
        chroma: color.chroma * VIVID,
        ..color
    }
    .to_rgb()
}

/// The row tint of `tag` on `background`: of the luminance of `background` with `percent`
/// percent of `tag` mixed in, so text reads on it as on that mix, but in `tag`'s hue and chroma,
/// so its color shows rather than a greyed shade of it (D-155).
fn tinted(background: u32, tag: u32, percent: u32) -> u32 {
    Oklch::from_rgb(tag).to_rgb_of_luminance(relative_luminance(mix(background, tag, percent)))
}

/// `from` with `percent` percent of `to` mixed in, channel by channel.
fn mix(from: u32, to: u32, percent: u32) -> u32 {
    [16, 8, 0].into_iter().fold(0, |mixed, shift| {
        let (a, b) = ((from >> shift) & 0xff, (to >> shift) & 0xff);
        let channel = (a * (100 - percent) + b * percent + 50) / 100;
        mixed | (channel << shift)
    })
}

/// What colors the terminal and the user allow.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum ColorSupport {
    /// `NO_COLOR` is set: no colors, only modifiers (N-UX-03).
    None,
    /// The 16 ANSI colors, all a terminal is taken to have unless `COLORTERM` says more.
    #[default]
    Ansi,
    /// 24-bit color, which `COLORTERM` says the terminal has.
    TrueColor,
}

impl ColorSupport {
    /// What the environment allows: none when `no_color`, the value of `NO_COLOR`, is set and
    /// not empty (no-color.org), truecolor when `colorterm`, the value of `COLORTERM`, is
    /// `truecolor` or `24bit`, else the 16 ANSI colors.
    #[must_use]
    pub fn detect(no_color: Option<&OsStr>, colorterm: Option<&OsStr>) -> Self {
        if no_color.is_some_and(|value| !value.is_empty()) {
            Self::None
        } else if colorterm.is_some_and(|value| value == "truecolor" || value == "24bit") {
            Self::TrueColor
        } else {
            Self::Ansi
        }
    }

    /// Why choosing a theme shows nothing new, when these colors keep every theme from showing
    /// its own: without truecolor each is drawn as Terminal Dark, and with `NO_COLOR` none has
    /// colors (ui.md §3, D-63, D-127).
    #[must_use]
    pub fn themes_note(self) -> Option<&'static str> {
        match self {
            Self::None => Some("NO_COLOR is set: themes show no colors"),
            Self::Ansi => Some("No truecolor here: themes show as Terminal Dark"),
            Self::TrueColor => None,
        }
    }
}

/// How a built-in theme gets its colors.
#[derive(Debug, Clone, Copy)]
enum Source {
    /// The terminal's 16 ANSI colors.
    Terminal,
    /// A truecolor palette: its background, surface, text, muted and accent colors, then its red, orange, yellow, green, blue and violet, each as `0xRRGGBB`,
    /// as [reference/themes.md](../../../../docs/reference/themes.md) lists them.
    Palette([u32; 5], [u32; 6]),
}

/// Which section of the theme pickers a built-in theme is listed in, by how light its background
/// is (D-153).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ThemeGroup {
    /// A dark background, and Terminal Dark.
    Dark,
    /// A light background.
    Light,
}

impl ThemeGroup {
    /// The headings of the sections, in the order the pickers list them: dark themes first.
    pub const HEADINGS: [&str; 2] = ["Dark Themes", "Light Themes"];

    /// The section's position in [`ThemeGroup::HEADINGS`].
    #[must_use]
    pub fn position(self) -> u8 {
        match self {
            Self::Dark => 0,
            Self::Light => 1,
        }
    }
}

/// One of the built-in themes, available without any settings file (FR-UI-08).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BuiltIn(usize);

#[expect(
    clippy::unreadable_literal,
    reason = "colors are written as the palettes write them, `#rrggbb`"
)]
/// Each built-in theme's name in `config.toml`, its name on screen, its section and its colors:
/// the terminal theme, then the truecolor ones of
/// [reference/themes.md](../../../../docs/reference/themes.md) in its order, dark ones first.
const THEMES: [(&str, &str, ThemeGroup, Source); 37] = [
    (
        "terminal-dark",
        "Terminal Dark",
        ThemeGroup::Dark,
        Source::Terminal,
    ),
    (
        "catppuccin-mocha",
        "Catppuccin Mocha",
        ThemeGroup::Dark,
        Source::Palette(
            [0x1e1e2e, 0x313244, 0xcdd6f4, 0x6c7086, 0xb4befe],
            [0xf38ba8, 0xfab387, 0xf9e2af, 0xa6e3a1, 0x89b4fa, 0xcba6f7],
        ),
    ),
    (
        "catppuccin-macchiato",
        "Catppuccin Macchiato",
        ThemeGroup::Dark,
        Source::Palette(
            [0x24273a, 0x363a4f, 0xcad3f5, 0x6e738d, 0xb7bdf8],
            [0xed8796, 0xf5a97f, 0xeed49f, 0xa6da95, 0x8aadf4, 0xc6a0f6],
        ),
    ),
    (
        "tokyo-night",
        "Tokyo Night",
        ThemeGroup::Dark,
        Source::Palette(
            [0x1a1b26, 0x292e42, 0xc0caf5, 0x565f89, 0x7dcfff],
            [0xf7768e, 0xff9e64, 0xe0af68, 0x9ece6a, 0x7aa2f7, 0xbb9af7],
        ),
    ),
    (
        "dracula",
        "Dracula",
        ThemeGroup::Dark,
        Source::Palette(
            [0x282a36, 0x44475a, 0xf8f8f2, 0x6272a4, 0xff79c6],
            [0xff5555, 0xffb86c, 0xf1fa8c, 0x50fa7b, 0x8be9fd, 0xbd93f9],
        ),
    ),
    (
        "nord",
        "Nord",
        ThemeGroup::Dark,
        Source::Palette(
            [0x2e3440, 0x434c5e, 0xd8dee9, 0x4c566a, 0x88c0d0],
            [0xbf616a, 0xd08770, 0xebcb8b, 0xa3be8c, 0x81a1c1, 0xb48ead],
        ),
    ),
    (
        "gruvbox-dark",
        "Gruvbox Dark",
        ThemeGroup::Dark,
        Source::Palette(
            [0x282828, 0x3c3836, 0xebdbb2, 0x928374, 0x8ec07c],
            [0xfb4934, 0xfe8019, 0xfabd2f, 0xb8bb26, 0x83a598, 0xd3869b],
        ),
    ),
    (
        "rose-pine",
        "Rosé Pine",
        ThemeGroup::Dark,
        Source::Palette(
            [0x191724, 0x26233a, 0xe0def4, 0x6e6a86, 0xc4a7e7],
            [0xeb6f92, 0xebbcba, 0xf6c177, 0x9ccfd8, 0x31748f, 0xc4a7e7],
        ),
    ),
    (
        "kanagawa-wave",
        "Kanagawa Wave",
        ThemeGroup::Dark,
        Source::Palette(
            [0x1f1f28, 0x2a2a37, 0xdcd7ba, 0x727169, 0x7fb4ca],
            [0xff5d62, 0xffa066, 0xe6c384, 0x98bb6c, 0x7e9cd8, 0x957fb8],
        ),
    ),
    (
        "kanagawa-dragon",
        "Kanagawa Dragon",
        ThemeGroup::Dark,
        Source::Palette(
            [0x181616, 0x393836, 0xc5c9c5, 0x737c73, 0x8ba4b0],
            [0xc4746e, 0xb6927b, 0xc4b28a, 0x87a987, 0x8ba4b0, 0x8992a7],
        ),
    ),
    (
        "everforest-dark",
        "Everforest Dark",
        ThemeGroup::Dark,
        Source::Palette(
            [0x2d353b, 0x3d484d, 0xd3c6aa, 0x859289, 0x83c092],
            [0xe67e80, 0xe69875, 0xdbbc7f, 0xa7c080, 0x7fbbb3, 0xd699b6],
        ),
    ),
    (
        "one-dark",
        "One Dark",
        ThemeGroup::Dark,
        Source::Palette(
            [0x282c34, 0x3e4451, 0xabb2bf, 0x5c6370, 0x56b6c2],
            [0xe06c75, 0xd19a66, 0xe5c07b, 0x98c379, 0x61afef, 0xc678dd],
        ),
    ),
    (
        "solarized-dark",
        "Solarized Dark",
        ThemeGroup::Dark,
        Source::Palette(
            [0x002b36, 0x073642, 0x839496, 0x586e75, 0x2aa198],
            [0xdc322f, 0xcb4b16, 0xb58900, 0x859900, 0x268bd2, 0x6c71c4],
        ),
    ),
    (
        "monokai",
        "Monokai",
        ThemeGroup::Dark,
        Source::Palette(
            [0x272822, 0x3c3d37, 0xf8f8f2, 0x75715e, 0x66d9ef],
            [0xf92672, 0xfd971f, 0xe6db74, 0xa6e22e, 0x66d9ef, 0xae81ff],
        ),
    ),
    (
        "github-dark",
        "GitHub Dark",
        ThemeGroup::Dark,
        Source::Palette(
            [0x0d1117, 0x161b22, 0xe6edf3, 0x6e7681, 0x58a6ff],
            [0xff7b72, 0xdb6d28, 0xd29922, 0x3fb950, 0x58a6ff, 0xa371f7],
        ),
    ),
    (
        "flexoki-dark",
        "Flexoki Dark",
        ThemeGroup::Dark,
        Source::Palette(
            [0x100f0f, 0x1c1b1a, 0xcecdc3, 0x6f6e69, 0x4385be],
            [0xd14d41, 0xda702c, 0xd0a215, 0x879a39, 0x4385be, 0x8b7ec8],
        ),
    ),
    (
        "melange-dark",
        "Melange Dark",
        ThemeGroup::Dark,
        Source::Palette(
            [0x292522, 0x34302c, 0xece1d7, 0x867462, 0xa3a9ce],
            [0xd47766, 0xe49b5d, 0xebc06d, 0x85b695, 0xa3a9ce, 0xcf9bc2],
        ),
    ),
    (
        "moonfly",
        "Moonfly",
        ThemeGroup::Dark,
        Source::Palette(
            [0x080808, 0x1c1c1c, 0xc6c6c6, 0x626262, 0x80a0ff],
            [0xff5d5d, 0xde935f, 0xe3c78a, 0x8cc85f, 0x80a0ff, 0xae81ff],
        ),
    ),
    (
        "nightfly",
        "Nightfly",
        ThemeGroup::Dark,
        Source::Palette(
            [0x011627, 0x092236, 0xc3ccdc, 0x7c8f8f, 0x82aaff],
            [0xfc514e, 0xf78c6c, 0xe3d18a, 0xa1cd5e, 0x82aaff, 0xae81ff],
        ),
    ),
    (
        "cyberdream",
        "Cyberdream",
        ThemeGroup::Dark,
        Source::Palette(
            [0x16181a, 0x1e2124, 0xffffff, 0x7b8496, 0x5ea1ff],
            [0xff6e5e, 0xffbd5e, 0xf1ff5e, 0x5eff6c, 0x5ea1ff, 0xbd5eff],
        ),
    ),
    (
        "synthwave-84",
        "Synthwave '84",
        ThemeGroup::Dark,
        Source::Palette(
            [0x262335, 0x34294f, 0xffffff, 0x848bbd, 0x36f9f6],
            [0xfe4450, 0xf97e72, 0xfede5d, 0x72f1b8, 0x36f9f6, 0xb893ce],
        ),
    ),
    (
        "ayu-mirage",
        "Ayu Mirage",
        ThemeGroup::Dark,
        Source::Palette(
            [0x242936, 0x1a1f29, 0xcccac2, 0x6e7c8f, 0xffcc66],
            [0xf28779, 0xffa659, 0xffcd66, 0xd5ff80, 0x73d0ff, 0xdfbfff],
        ),
    ),
    (
        "material-palenight",
        "Material Palenight",
        ThemeGroup::Dark,
        Source::Palette(
            [0x292d3e, 0x343b51, 0xa6accd, 0x676e95, 0xc792ea],
            [0xff5370, 0xf78c6c, 0xffcb6b, 0xc3e88d, 0x82aaff, 0xbb80b3],
        ),
    ),
    (
        "poimandres",
        "Poimandres",
        ThemeGroup::Dark,
        Source::Palette(
            [0x1b1e28, 0x303340, 0xa6accd, 0x767c9d, 0x5de4c7],
            [0xd0679d, 0xfcc5e9, 0xfffac2, 0x5fb3a1, 0x89ddff, 0xf087bd],
        ),
    ),
    (
        "star-trek-tng",
        "Star Trek TNG",
        ThemeGroup::Dark,
        Source::Palette(
            [0x000000, 0x1a121a, 0xffcc99, 0x664466, 0xcc99cc],
            [0xcc6666, 0xffcc66, 0xffff99, 0x99cc99, 0x99ccff, 0x9999cc],
        ),
    ),
    (
        "catppuccin-latte",
        "Catppuccin Latte",
        ThemeGroup::Light,
        Source::Palette(
            [0xeff1f5, 0xccd0da, 0x4c4f69, 0x9ca0b0, 0x7287fd],
            [0xd20f39, 0xfe640b, 0xdf8e1d, 0x40a02b, 0x1e66f5, 0x8839ef],
        ),
    ),
    (
        "tokyo-night-day",
        "Tokyo Night Day",
        ThemeGroup::Light,
        Source::Palette(
            [0xe1e2e7, 0xc4c8da, 0x3760bf, 0x848cb5, 0x007197],
            [0xf52a65, 0xb15c00, 0x8c6c3e, 0x587539, 0x2e7de9, 0x9854f1],
        ),
    ),
    (
        "rose-pine-dawn",
        "Rosé Pine Dawn",
        ThemeGroup::Light,
        Source::Palette(
            [0xfaf4ed, 0xf2e9e1, 0x575279, 0x9893a5, 0x907aa9],
            [0xb4637a, 0xd7827e, 0xea9d34, 0x56949f, 0x286983, 0x907aa9],
        ),
    ),
    (
        "everforest-light",
        "Everforest Light",
        ThemeGroup::Light,
        Source::Palette(
            [0xfdf6e3, 0xefebd4, 0x5c6a72, 0x939f91, 0x35a77c],
            [0xf85552, 0xf57d26, 0xdfa000, 0x8da101, 0x3a94c5, 0xdf69ba],
        ),
    ),
    (
        "one-light",
        "One Light",
        ThemeGroup::Light,
        Source::Palette(
            [0xfafafa, 0xe5e5e6, 0x383a42, 0xa0a1a7, 0x0184bc],
            [0xe45649, 0x986801, 0xc18401, 0x50a14f, 0x4078f2, 0xa626a4],
        ),
    ),
    (
        "solarized-light",
        "Solarized Light",
        ThemeGroup::Light,
        Source::Palette(
            [0xfdf6e3, 0xeee8d5, 0x657b83, 0x93a1a1, 0x2aa198],
            [0xdc322f, 0xcb4b16, 0xb58900, 0x859900, 0x268bd2, 0x6c71c4],
        ),
    ),
    (
        "gruvbox-light",
        "Gruvbox Light",
        ThemeGroup::Light,
        Source::Palette(
            [0xfbf1c7, 0xebdbb2, 0x3c3836, 0x928374, 0x427b58],
            [0x9d0006, 0xaf3a03, 0xb57614, 0x79740e, 0x076678, 0x8f3f71],
        ),
    ),
    (
        "github-light",
        "GitHub Light",
        ThemeGroup::Light,
        Source::Palette(
            [0xffffff, 0xf6f8fa, 0x1f2328, 0x6e7781, 0x0969da],
            [0xcf222e, 0xbc4c00, 0x9a6700, 0x1a7f37, 0x0969da, 0x8250df],
        ),
    ),
    (
        "flexoki-light",
        "Flexoki Light",
        ThemeGroup::Light,
        Source::Palette(
            [0xfffcf0, 0xf2f0e5, 0x100f0f, 0x878580, 0x205ea6],
            [0xaf3029, 0xbc5215, 0x8e6b01, 0x66800b, 0x205ea6, 0x5e409d],
        ),
    ),
    (
        "melange-light",
        "Melange Light",
        ThemeGroup::Light,
        Source::Palette(
            [0xf1f1f1, 0xe9e1db, 0x54433a, 0x7d6658, 0x465aa4],
            [0xbf0021, 0xbc5c00, 0xa06d00, 0x3a684a, 0x465aa4, 0x904180],
        ),
    ),
    (
        "dayfox",
        "Dayfox",
        ThemeGroup::Light,
        Source::Palette(
            [0xf6f2ee, 0xe4dcd4, 0x3d2b5a, 0x837a72, 0x2848a9],
            [0xa5222f, 0x955f61, 0xac5402, 0x396847, 0x2848a9, 0x6e33ce],
        ),
    ),
    (
        "ayu-light",
        "Ayu Light",
        ThemeGroup::Light,
        Source::Palette(
            [0xfcfcfc, 0xf0f1f3, 0x5c6166, 0xadaeb1, 0xf29718],
            [0xf07171, 0xfa8532, 0xeba400, 0x86b300, 0x22a4e6, 0xa37acc],
        ),
    ),
];

/// Each built-in theme's truecolor colors once worked out, as the screen asks for them on every
/// frame and making tags vivid takes many steps (D-155).
static TRUECOLOR: [OnceLock<Theme>; THEMES.len()] = [const { OnceLock::new() }; THEMES.len()];

impl BuiltIn {
    /// The theme used until one is chosen: Terminal Dark (D-63).
    pub const DEFAULT: Self = Self(0);

    /// Every built-in theme, in the order the theme picker lists them.
    pub fn all() -> impl Iterator<Item = Self> {
        (0..THEMES.len()).map(Self)
    }

    /// The theme at `position` in [`BuiltIn::all`], if there is one.
    #[must_use]
    pub fn nth(position: usize) -> Option<Self> {
        (position < THEMES.len()).then_some(Self(position))
    }

    /// The theme's position in [`BuiltIn::all`].
    #[must_use]
    pub fn position(self) -> usize {
        self.0
    }

    /// The theme `config.toml` names `id`, such as `nord`.
    #[must_use]
    pub fn named(id: &str) -> Option<Self> {
        Self::all().find(|theme| theme.id() == id)
    }

    /// The theme's name in `config.toml`, such as `catppuccin-mocha`.
    #[must_use]
    pub fn id(self) -> &'static str {
        self.entry().0
    }

    /// The theme's name on screen, such as `Catppuccin Mocha`.
    #[must_use]
    pub fn name(self) -> &'static str {
        self.entry().1
    }

    /// The section of the theme pickers it is listed in.
    #[must_use]
    pub fn group(self) -> ThemeGroup {
        self.entry().2
    }

    /// The colors the theme is drawn in with `support`: none without colors, and Terminal Dark
    /// when it is a truecolor theme and the terminal lacks truecolor, so that every theme is
    /// usable in 16 colors (N-UX-03, D-63). With truecolor, Terminal Dark is drawn in the RGB
    /// colors of `terminal`, the colors the terminal reported, when it reported them (D-128).
    #[must_use]
    pub fn colors(self, support: ColorSupport, terminal: Option<&TerminalColors>) -> Theme {
        match (self.entry().3, support) {
            (_, ColorSupport::None) => Theme::PLAIN,
            (Source::Terminal, ColorSupport::TrueColor) => terminal
                .map_or_else(Theme::terminal, |terminal| {
                    Theme::terminal().resolved(terminal)
                }),
            (_, ColorSupport::Ansi) => Theme::terminal(),
            (Source::Palette(base, hues), ColorSupport::TrueColor) => self.truecolor(base, hues),
        }
    }

    /// The colors of the truecolor palette `base` and `hues`, the theme's, from [`TRUECOLOR`].
    fn truecolor(self, base: [u32; 5], hues: [u32; 6]) -> Theme {
        *TRUECOLOR
            .get(self.0)
            .expect("a built-in theme is made only from a position in THEMES")
            .get_or_init(|| Theme::from_palette(base, hues))
    }

    /// The theme's row of [`THEMES`].
    fn entry(self) -> (&'static str, &'static str, ThemeGroup, Source) {
        THEMES
            .get(self.0)
            .copied()
            .expect("a built-in theme is made only from a position in THEMES")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn named(id: &str) -> BuiltIn {
        BuiltIn::named(id).unwrap()
    }

    /// Every color of `theme`, each with what it is for.
    fn roles(theme: &Theme) -> Vec<(String, Color)> {
        let mut roles = vec![
            ("background".to_owned(), theme.background),
            ("text".to_owned(), theme.text),
            ("dim_text".to_owned(), theme.dim_text),
            ("primary".to_owned(), theme.primary),
            ("accent".to_owned(), theme.accent),
            ("selection".to_owned(), theme.selection),
            ("focus".to_owned(), theme.focus),
            ("current_line".to_owned(), theme.current_line),
            ("band_text".to_owned(), theme.band_text),
            ("headers".to_owned(), theme.headers),
            ("rule".to_owned(), theme.rule),
            ("link".to_owned(), theme.link),
            ("start".to_owned(), theme.start),
            ("due".to_owned(), theme.due),
            ("overdue".to_owned(), theme.overdue),
            ("error".to_owned(), theme.error),
            ("warning".to_owned(), theme.warning()),
        ];
        for color in TagColor::ALL {
            roles.push((format!("{color:?}"), theme.tag(color)));
            roles.push((format!("{color:?} tint"), theme.tint(color, false)));
            roles.push((format!("{color:?} focused tint"), theme.tint(color, true)));
        }
        roles
    }

    // N-UX-03
    #[test]
    fn no_color_leaves_out_every_color() {
        assert_eq!(
            ColorSupport::detect(Some("1".as_ref()), Some("truecolor".as_ref())),
            ColorSupport::None
        );
        assert_eq!(
            ColorSupport::detect(Some("".as_ref()), None),
            ColorSupport::Ansi,
            "an empty NO_COLOR does not count"
        );
        for theme in BuiltIn::all() {
            for (role, color) in roles(&theme.colors(ColorSupport::None, None)) {
                assert_eq!(color, Color::Reset, "{} {role}", theme.id());
            }
        }
    }

    // ui.md §3
    #[test]
    fn colorterm_says_whether_the_terminal_has_truecolor() {
        for value in ["truecolor", "24bit"] {
            assert_eq!(
                ColorSupport::detect(None, Some(value.as_ref())),
                ColorSupport::TrueColor
            );
        }
        for value in [Some("256color"), Some(""), Some("TRUECOLOR "), None] {
            assert_eq!(
                ColorSupport::detect(None, value.map(OsStr::new)),
                ColorSupport::Ansi,
                "{value:?}"
            );
        }
        assert_eq!(ColorSupport::default(), ColorSupport::Ansi);
    }

    // FR-UI-08, D-153
    #[test]
    fn the_thirty_six_themes_and_the_terminal_one_are_built_in() {
        let names: Vec<&str> = BuiltIn::all().map(BuiltIn::name).collect();
        assert_eq!(
            names,
            [
                "Terminal Dark",
                "Catppuccin Mocha",
                "Catppuccin Macchiato",
                "Tokyo Night",
                "Dracula",
                "Nord",
                "Gruvbox Dark",
                "Rosé Pine",
                "Kanagawa Wave",
                "Kanagawa Dragon",
                "Everforest Dark",
                "One Dark",
                "Solarized Dark",
                "Monokai",
                "GitHub Dark",
                "Flexoki Dark",
                "Melange Dark",
                "Moonfly",
                "Nightfly",
                "Cyberdream",
                "Synthwave '84",
                "Ayu Mirage",
                "Material Palenight",
                "Poimandres",
                "Star Trek TNG",
                "Catppuccin Latte",
                "Tokyo Night Day",
                "Rosé Pine Dawn",
                "Everforest Light",
                "One Light",
                "Solarized Light",
                "Gruvbox Light",
                "GitHub Light",
                "Flexoki Light",
                "Melange Light",
                "Dayfox",
                "Ayu Light",
            ]
        );
        for (position, theme) in BuiltIn::all().enumerate() {
            assert_eq!(theme.position(), position);
            assert_eq!(BuiltIn::nth(position), Some(theme));
            assert_eq!(BuiltIn::named(theme.id()), Some(theme));
            let id = theme
                .name()
                .to_lowercase()
                .replace(' ', "-")
                .replace('é', "e")
                .replace('\'', "");
            assert_eq!(theme.id(), id);
        }
        assert_eq!(BuiltIn::nth(37), None);
        assert_eq!(BuiltIn::named("Nord"), None, "names in the file are ids");
        assert_eq!(BuiltIn::named("terminal-light"), None, "removed (D-63)");
        assert_eq!(BuiltIn::DEFAULT, named("terminal-dark"));
    }

    /// The relative luminance of `color`, from 0 for black to 1 for white (WCAG 2.2).
    fn luminance(color: Color) -> f64 {
        let Color::Rgb(r, g, b) = color else { panic!() };
        let linear = |channel: u8| {
            let value = f64::from(channel) / 255.0;
            if value <= 0.040_45 {
                value / 12.92
            } else {
                ((value + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * linear(r) + 0.7152 * linear(g) + 0.0722 * linear(b)
    }

    // D-153
    #[test]
    fn themes_are_listed_dark_ones_first_each_in_the_section_its_background_says() {
        assert_eq!(ThemeGroup::HEADINGS, ["Dark Themes", "Light Themes"]);
        assert_eq!(ThemeGroup::Dark.position(), 0);
        assert_eq!(ThemeGroup::Light.position(), 1);
        assert_eq!(named("terminal-dark").group(), ThemeGroup::Dark);
        let groups: Vec<ThemeGroup> = BuiltIn::all().map(BuiltIn::group).collect();
        let first_light = groups
            .iter()
            .position(|&group| group == ThemeGroup::Light)
            .unwrap();
        assert_eq!(first_light, 25, "Terminal Dark and 24 dark themes");
        assert!(
            groups[first_light..]
                .iter()
                .all(|&group| group == ThemeGroup::Light),
            "every light theme comes after every dark one"
        );
        for theme in BuiltIn::all().skip(1) {
            let colors = theme.colors(ColorSupport::TrueColor, None);
            let (id, light) = (theme.id(), luminance(colors.background) > 0.5);
            let group = if light {
                ThemeGroup::Light
            } else {
                ThemeGroup::Dark
            };
            assert_eq!(theme.group(), group, "{id}");
        }
    }

    // FR-UI-08: the text of every truecolor theme reads on its background and its band, by at
    // least 4:1 on the background and WCAG's 3:1 for large text on the band rather than 4.5:1, as Solarized and Tokyo Night Day are
    // low-contrast by design.
    #[test]
    fn every_truecolor_theme_has_readable_text() {
        let contrast = |a: Color, b: Color| {
            let (a, b) = (luminance(a), luminance(b));
            (a.max(b) + 0.05) / (a.min(b) + 0.05)
        };
        for theme in BuiltIn::all().skip(1) {
            let colors = theme.colors(ColorSupport::TrueColor, None);
            let id = theme.id();
            assert!(contrast(colors.text, colors.background) >= 4.0, "{id}");
            assert!(
                contrast(colors.band_text, colors.current_line) >= 3.0,
                "{id}"
            );
        }
    }

    // N-UX-03, D-63
    #[test]
    fn terminal_dark_uses_only_the_16_ansi_colors_but_for_notes_and_tints() {
        let ansi = [
            Color::Reset,
            Color::Black,
            Color::Red,
            Color::Green,
            Color::Yellow,
            Color::Blue,
            Color::Magenta,
            Color::Cyan,
            Color::Gray,
            Color::DarkGray,
            Color::LightRed,
            Color::LightGreen,
            Color::LightYellow,
            Color::LightBlue,
            Color::LightMagenta,
            Color::LightCyan,
            Color::White,
        ];
        let dark = named("terminal-dark").colors(ColorSupport::Ansi, None);
        for (role, color) in roles(&dark) {
            if ["dim_text", "band_text"].contains(&role.as_str()) || role.ends_with("tint") {
                continue;
            }
            assert!(ansi.contains(&color), "{role}: {color:?}");
        }
        assert_eq!(dark.dim_text, Color::Indexed(248), "grey 248 (D-37)");
        assert_eq!(
            dark.band_text,
            Color::Indexed(255),
            "grey 255, light on the band and tints whatever the palette (D-125)"
        );
        assert_eq!(
            dark,
            named("terminal-dark").colors(ColorSupport::TrueColor, None)
        );
        assert_eq!(
            (dark.background, dark.text, dark.primary, dark.current_line),
            (Color::Reset, Color::Reset, Color::LightBlue, Color::Black)
        );
    }

    // FR-TAG-05, D-48, D-119, D-138, D-155
    #[test]
    fn terminal_dark_tints_rows_in_dark_shades_of_the_256_colors() {
        let dark = named("terminal-dark").colors(ColorSupport::Ansi, None);
        let tints = TagColor::ALL.map(|color| (dark.tint(color, false), dark.tint(color, true)));
        assert_eq!(
            tints,
            [(88, 124), (58, 100), (22, 28), (19, 21)]
                .map(|(plain, focused)| (Color::Indexed(plain), Color::Indexed(focused)))
        );
    }

    // D-128
    #[test]
    fn terminal_dark_with_truecolor_is_drawn_in_the_colors_the_terminal_reported() {
        let ansi = std::array::from_fn(|index| Some([u8::try_from(index).unwrap(), 100, 200]));
        let terminal = TerminalColors::new([10, 20, 30], [240, 230, 220], ansi);
        let dark = named("terminal-dark").colors(ColorSupport::TrueColor, Some(&terminal));
        for (role, color) in roles(&dark) {
            assert!(matches!(color, Color::Rgb(..)), "{role}: {color:?}");
        }
        assert_eq!(
            (dark.background, dark.text, dark.primary, dark.current_line),
            (
                Color::Rgb(10, 20, 30),
                Color::Rgb(240, 230, 220),
                Color::Rgb(12, 100, 200),
                Color::Rgb(0, 100, 200)
            )
        );
        assert_eq!(dark.dim_text, Color::Rgb(168, 168, 168), "grey 248 (D-37)");
        assert_eq!(dark.tint(TagColor::Yellow, false), Color::Rgb(95, 95, 0));
        assert_eq!(dark.tint(TagColor::Yellow, true), Color::Rgb(135, 135, 0));
    }

    // D-63, D-128
    #[test]
    fn only_terminal_dark_with_truecolor_takes_the_terminals_colors() {
        let terminal = TerminalColors::new([10, 20, 30], [240, 230, 220], [None; 16]);
        let dark = named("terminal-dark").colors(ColorSupport::Ansi, None);
        assert_eq!(
            named("terminal-dark").colors(ColorSupport::Ansi, Some(&terminal)),
            dark
        );
        assert_eq!(
            named("nord").colors(ColorSupport::Ansi, Some(&terminal)),
            dark
        );
        assert_eq!(
            named("nord").colors(ColorSupport::TrueColor, Some(&terminal)),
            named("nord").colors(ColorSupport::TrueColor, None)
        );
        assert_eq!(
            named("terminal-dark").colors(ColorSupport::None, Some(&terminal)),
            Theme::PLAIN
        );
    }

    // N-UX-03, D-63
    #[test]
    fn a_truecolor_theme_without_truecolor_is_terminal_dark() {
        let dark = named("terminal-dark").colors(ColorSupport::Ansi, None);
        for theme in BuiltIn::all().skip(1) {
            let colors = theme.colors(ColorSupport::Ansi, None);
            assert_eq!(colors, dark, "{}", theme.id());
        }
    }

    // D-37, D-63
    #[test]
    fn notes_are_dimmed_in_every_theme_with_colors() {
        for theme in BuiltIn::all() {
            for support in [ColorSupport::Ansi, ColorSupport::TrueColor] {
                let colors = theme.colors(support, None);
                let notes = colors.dim_text;
                let id = theme.id();
                assert_ne!(notes, colors.text, "{id} {support:?}");
                assert!(
                    ![Color::Reset, Color::Gray, Color::White].contains(&notes),
                    "{id} {support:?}: terminals draw {notes:?} as their default foreground"
                );
                assert!(
                    ![Color::DarkGray, Color::Black].contains(&notes),
                    "{id} {support:?}: {notes:?} is as dim as a done block"
                );
            }
        }
    }

    // FR-UI-08, reference/themes.md
    #[test]
    #[expect(
        clippy::unreadable_literal,
        reason = "colors as the palettes write them"
    )]
    fn a_truecolor_theme_takes_its_roles_from_its_palette() {
        let nord = named("nord").colors(ColorSupport::TrueColor, None);
        let rgb = Color::from_u32;
        assert_eq!(nord.background, rgb(0x2e3440));
        assert_eq!(nord.text, rgb(0xd8dee9));
        assert_eq!(nord.current_line, rgb(0x434c5e));
        assert_eq!(nord.band_text, nord.text);
        assert_eq!(nord.rule, rgb(0x4c566a));
        assert_eq!(
            [nord.primary, nord.focus, nord.selection],
            [rgb(0x88c0d0); 3]
        );
        assert_eq!(nord.accent, rgb(0xd08770), "orange");
        assert_eq!(nord.headers, rgb(0xb48ead), "violet");
        assert_eq!(nord.link, rgb(0x81a1c1), "blue");
        assert_eq!(nord.start, rgb(0xa3be8c), "green");
        assert_eq!([nord.due, nord.overdue, nord.error], [rgb(0xbf616a); 3]);
        // The palette's yellow `#ebcb8b` and green `#a3be8c`, more vivid (D-155).
        assert_eq!(nord.warning(), rgb(0xf6c869));
        assert_eq!(nord.tag(TagColor::Green), rgb(0x9cc27a));
        // A quarter of the way from the text to the background, rounded.
        assert_eq!(nord.dim_text, rgb(0xaeb4bf));
        // The palette's red `#bf616a` as dark as the background with 15% and 25% of it mixed in,
        // `#443b46` and `#523f4b` (D-155).
        assert_eq!(nord.tint(TagColor::Red, false), rgb(0x751d2c));
        assert_eq!(nord.tint(TagColor::Red, true), rgb(0x7d2533));
        let latte = named("catppuccin-latte").colors(ColorSupport::TrueColor, None);
        assert_eq!(latte.background, rgb(0xeff1f5));
        assert_eq!(
            latte.tag(TagColor::Blue),
            rgb(0x1262ff),
            "#1e66f5, more vivid"
        );
    }

    /// The chroma and Oklch hue of `color`, an RGB color.
    fn chroma_and_hue(color: Color) -> (f64, f64) {
        let Color::Rgb(r, g, b) = color else { panic!() };
        let color = Oklch::from_rgb(u32::from_be_bytes([0, r, g, b]));
        (color.chroma, color.hue)
    }

    // D-155: tags are more vivid than their palette's colors, as light and of the same hue, and
    // row tints show their tag's color rather than a greyed shade of it, with text reading on
    // them as on a plain mix of the background and the tag.
    #[test]
    fn every_truecolor_theme_draws_its_tags_and_tints_vivid() {
        let contrast = |a: Color, b: Color| {
            let (a, b) = (luminance(a), luminance(b));
            (a.max(b) + 0.05) / (a.min(b) + 0.05)
        };
        let rgb = Color::from_u32;
        let (mut vivid, mut tags, mut gain) = (0, 0, 0.0);
        for (id, _, _, source) in THEMES {
            let Source::Palette([background, ..], [red, _, yellow, green, blue, _]) = source else {
                continue;
            };
            let colors = named(id).colors(ColorSupport::TrueColor, None);
            for (color, palette) in TagColor::ALL.into_iter().zip([red, yellow, green, blue]) {
                let tag = colors.tag(color);
                let (tag_chroma, tag_hue) = chroma_and_hue(tag);
                let (palette_chroma, palette_hue) = chroma_and_hue(rgb(palette));
                let at = format!("{id} {color:?}");
                assert!(tag_chroma > palette_chroma - 0.002, "{at}: {tag:?}");
                vivid += usize::from(tag_chroma > palette_chroma * 1.1);
                tags += 1;
                assert!(tag_chroma < palette_chroma * VIVID + 0.01, "{at}: {tag:?}");
                assert!((tag_hue - palette_hue).abs() < 0.05, "{at}: {tag:?}");
                assert!(
                    (luminance(tag) / luminance(rgb(palette)) - 1.0).abs() < 0.1,
                    "{at}: {tag:?} as light as {palette:06x}"
                );
                for (focused, percent) in [(false, TINT.0), (true, TINT.1)] {
                    let tint = colors.tint(color, focused);
                    let plain = rgb(mix(background, palette, percent));
                    let (tint_chroma, tint_hue) = chroma_and_hue(tint);
                    gain += tint_chroma / chroma_and_hue(plain).0;
                    assert!(
                        tint_chroma > chroma_and_hue(plain).0 * 0.95,
                        "{at} {focused}: {tint:?} more colorful than {plain:?}"
                    );
                    assert!((tint_hue - tag_hue).abs() < 0.3, "{at} {focused}: {tint:?}");
                    let (now, before) = (contrast(colors.text, tint), contrast(colors.text, plain));
                    assert!(
                        now > before * 0.97,
                        "{at} {focused}: {now} against {before}"
                    );
                }
            }
        }
        let gain = gain / f64::from(u32::try_from(tags * 2).unwrap());
        assert!(
            gain > 1.5,
            "tints are {gain} times as colorful as plain mixes on average"
        );
        assert!(
            vivid * 2 > tags,
            "{vivid} of {tags} tags, the rest already about as vivid as sRGB gets"
        );
    }

    #[test]
    fn every_truecolor_theme_tells_its_parts_apart() {
        for theme in BuiltIn::all().skip(1) {
            let colors = theme.colors(ColorSupport::TrueColor, None);
            let id = theme.id();
            assert_ne!(colors.text, colors.background, "{id}");
            assert_ne!(colors.current_line, colors.background, "{id}");
            for color in TagColor::ALL {
                let (plain, focused) = (colors.tint(color, false), colors.tint(color, true));
                assert_ne!(plain, colors.background, "{id} {color:?}");
                assert_ne!(plain, focused, "{id} {color:?}");
            }
        }
    }

    // FR-UI-08, reference/themes.md
    #[test]
    fn star_trek_tng_uses_lcars_violet_and_gold_on_black() {
        let theme = named("star-trek-tng").colors(ColorSupport::TrueColor, None);
        assert_eq!(theme.background, Color::Rgb(0, 0, 0));
        assert_eq!(theme.text, Color::Rgb(0xff, 0xcc, 0x99));
        assert_eq!(theme.primary, Color::Rgb(0xcc, 0x99, 0xcc));
        assert_eq!(theme.accent, Color::Rgb(0xff, 0xcc, 0x66));
        assert_eq!(theme.headers, Color::Rgb(0x99, 0x99, 0xcc));
        assert_eq!(theme.current_line, Color::Rgb(0x1a, 0x12, 0x1a));
        assert_eq!(theme.rule, Color::Rgb(0x66, 0x44, 0x66));
        assert_eq!(theme.error, Color::Rgb(0xcc, 0x66, 0x66));
        assert_eq!(theme.warning(), Color::Rgb(0xff, 0xff, 0x99));
        assert_eq!(theme.start, Color::Rgb(0x99, 0xcc, 0x99));
        assert_eq!(theme.link, Color::Rgb(0x99, 0xcc, 0xff));
    }
}

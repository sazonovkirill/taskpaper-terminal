//! Theme files in the format of [tui-themes](https://github.com/sazonovkirill/tui-themes), the
//! themes taskpaper-terminal shares with terminal-notes and textual-items++
//! ([reference/themes.md](../../../../docs/reference/themes.md)): reading one into its themes,
//! refusing a file that breaks a rule of the format. Hides the format.

use thiserror::Error;
use toml_edit::{Document, Item, TableLike};

use super::colors::{Source, ThemeGroup};

/// One theme of a file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Entry {
    /// Its name in `config.toml`, such as `nord`.
    pub(super) id: String,
    /// Its name on screen, such as `Nord`.
    pub(super) name: String,
    /// The theme picker's section it is listed in.
    pub(super) group: ThemeGroup,
    /// Its colors.
    pub(super) source: Source,
}

/// Why a file is not a theme file.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum FormatError {
    /// The file is not TOML.
    #[error("line {line}: {message}")]
    Syntax {
        /// The line, counted from 1.
        line: usize,
        /// What the parser reported.
        message: String,
    },
    /// The file is not of the one version of the format there is.
    #[error("`schema` must be 1")]
    Schema,
    /// The file holds no theme.
    #[error("no [[theme]] tables")]
    NoThemes,
    /// A theme breaks a rule of the format.
    #[error("theme {number}: {problem}")]
    Theme {
        /// The theme's position in the file, counted from 1.
        number: usize,
        /// The rule it breaks.
        problem: String,
    },
}

/// The keys a theme may have.
const KEYS: [&str; 8] = [
    "id", "name", "group", "kind", "origin", "license", "palette", "extra",
];

/// The colors of a palette, in the order of [`Source::Palette`]: background, surface, text, muted
/// and accent, then red, orange, yellow, green, blue and violet.
const SLOTS: [&str; 11] = [
    "background",
    "surface",
    "text",
    "muted",
    "accent",
    "red",
    "orange",
    "yellow",
    "green",
    "blue",
    "violet",
];

/// The further hues a theme may give, which other apps use.
const EXTRAS: [&str; 2] = ["cyan", "pink"];

/// The themes of `text`, a theme file, in its order.
///
/// # Errors
///
/// When the file breaks a rule of the format; its first problem.
pub(super) fn parse(text: &str) -> Result<Vec<Entry>, FormatError> {
    let document = Document::parse(text).map_err(|error| {
        let at = error.span().map_or(0, |span| span.start);
        FormatError::Syntax {
            line: text.get(..at).unwrap_or(text).matches('\n').count() + 1,
            message: error.message().to_owned(),
        }
    })?;
    let table = document.as_table();
    if table.get("schema").and_then(Item::as_integer) != Some(1) {
        return Err(FormatError::Schema);
    }
    let themes = table
        .get("theme")
        .and_then(Item::as_array_of_tables)
        .ok_or(FormatError::NoThemes)?;
    themes
        .iter()
        .enumerate()
        .map(|(position, theme)| {
            entry(theme).map_err(|problem| FormatError::Theme {
                number: position + 1,
                problem,
            })
        })
        .collect()
}

/// The theme `table` describes, or the rule it breaks.
fn entry(table: &dyn TableLike) -> Result<Entry, String> {
    if let Some((key, _)) = table.iter().find(|(key, _)| !KEYS.contains(key)) {
        return Err(format!("unknown key `{key}`"));
    }
    let id = text(table, "id")?;
    if !id.split('-').all(|word| {
        !word.is_empty()
            && word
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
    }) {
        return Err(format!(
            "id \"{id}\" is not lower case words joined by hyphens"
        ));
    }
    let name = text(table, "name")?;
    let group = match text(table, "group")? {
        "dark" => ThemeGroup::Dark,
        "light" => ThemeGroup::Light,
        other => {
            return Err(format!(
                "group \"{other}\" is neither \"dark\" nor \"light\""
            ));
        }
    };
    let kind = match table.get("kind") {
        Some(_) => text(table, "kind")?,
        None => "palette",
    };
    let source = match kind {
        "terminal" if table.contains_key("palette") || table.contains_key("extra") => {
            return Err("a terminal theme has no palette".to_owned());
        }
        "terminal" => Source::Terminal,
        "palette" => palette(table, group)?,
        other => {
            return Err(format!(
                "kind \"{other}\" is neither \"palette\" nor \"terminal\""
            ));
        }
    };
    Ok(Entry {
        id: id.to_owned(),
        name: name.to_owned(),
        group,
        source,
    })
}

/// The colors of the palette theme `table`, listed in `group`, or the rule it breaks.
fn palette(table: &dyn TableLike, group: ThemeGroup) -> Result<Source, String> {
    for key in ["origin", "license"] {
        text(table, key)?;
    }
    let colors = table
        .get("palette")
        .and_then(Item::as_table_like)
        .ok_or("no [theme.palette]")?;
    let mut slots = [0; 11];
    for (slot, name) in slots.iter_mut().zip(SLOTS) {
        *slot = color(colors, name)?.ok_or(format!("no {name}"))?;
    }
    if let Some(extra) = table.get("extra") {
        let extra = extra.as_table_like().ok_or("`extra` is not a table")?;
        for name in EXTRAS {
            color(extra, name)?;
        }
        unknown_color(extra, &EXTRAS)?;
    }
    unknown_color(colors, &SLOTS)?;
    let [background, surface, text, ..] = slots;
    // The rules check.py holds tui-themes' own file to, so a user's theme reads as well.
    let light = luminance(background) > 0.5;
    if light != (group == ThemeGroup::Light) {
        return Err(format!(
            "its group is {} but its background is {}",
            if light { "dark" } else { "light" },
            if light { "light" } else { "dark" },
        ));
    }
    for (on, name, least) in [(background, "background", 4.0), (surface, "surface", 3.0)] {
        let ratio = contrast(text, on);
        if ratio < least {
            return Err(format!("text on {name} is {ratio:.2}:1, under {least}:1"));
        }
    }
    let [b0, b1, b2, b3, b4, h0, h1, h2, h3, h4, h5] = slots;
    Ok(Source::Palette(
        [b0, b1, b2, b3, b4],
        [h0, h1, h2, h3, h4, h5],
    ))
}

/// The text `table` holds at `key`, which may not be blank.
fn text<'a>(table: &'a dyn TableLike, key: &str) -> Result<&'a str, String> {
    table
        .get(key)
        .and_then(Item::as_str)
        .filter(|value| !value.trim().is_empty())
        .ok_or_else(|| format!("no {key}"))
}

/// The color `table` holds at `key`, written `#rrggbb` in lower case, if it holds one.
fn color(table: &dyn TableLike, key: &str) -> Result<Option<u32>, String> {
    let Some(item) = table.get(key) else {
        return Ok(None);
    };
    item.as_str()
        .and_then(|value| value.strip_prefix('#'))
        .filter(|hex| {
            hex.len() == 6
                && hex
                    .chars()
                    .all(|c| c.is_ascii_digit() || matches!(c, 'a'..='f'))
        })
        .and_then(|hex| u32::from_str_radix(hex, 16).ok())
        .map(Some)
        .ok_or_else(|| format!("{key} is not #rrggbb in lower case"))
}

/// Refuses a color in `table` that is none of `known`.
fn unknown_color(table: &dyn TableLike, known: &[&str]) -> Result<(), String> {
    match table.iter().find(|(key, _)| !known.contains(key)) {
        Some((key, _)) => Err(format!("unknown color `{key}`")),
        None => Ok(()),
    }
}

/// The relative luminance of `color`, `0xRRGGBB`, from 0 for black to 1 for white (WCAG 2.2).
fn luminance(color: u32) -> f64 {
    let linear = |shift: u32| {
        let value = f64::from((color >> shift) & 0xff) / 255.0;
        if value <= 0.040_45 {
            value / 12.92
        } else {
            ((value + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * linear(16) + 0.7152 * linear(8) + 0.0722 * linear(0)
}

/// The contrast ratio of two colors, from 1 to 21 (WCAG 2.2).
fn contrast(a: u32, b: u32) -> f64 {
    let (a, b) = (luminance(a), luminance(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

#[cfg(test)]
mod tests {
    use super::*;

    const VENDORED: &str = include_str!("../../../themes/themes.toml");

    /// A file of one palette theme: Nord, with `change` applied to its text.
    fn nord(change: impl Fn(&str) -> String) -> String {
        change(
            "schema = 1\n\n[[theme]]\nid = \"nord\"\nname = \"Nord\"\ngroup = \"dark\"\n\
             origin = \"https://www.nordtheme.com\"\nlicense = \"MIT\"\n\n[theme.palette]\n\
             background = \"#2e3440\"\nsurface = \"#434c5e\"\ntext = \"#d8dee9\"\n\
             muted = \"#4c566a\"\naccent = \"#88c0d0\"\nred = \"#bf616a\"\n\
             orange = \"#d08770\"\nyellow = \"#ebcb8b\"\ngreen = \"#a3be8c\"\n\
             blue = \"#81a1c1\"\nviolet = \"#b48ead\"\n",
        )
    }

    /// The problem of the one theme of `text`.
    fn problem(text: &str) -> String {
        let error = parse(text)
            .expect_err("the theme breaks a rule")
            .to_string();
        let prefix = "theme 1: ";
        assert!(error.starts_with(prefix), "{error}");
        error[prefix.len()..].to_owned()
    }

    // reference/themes.md: the built-in themes are tui-themes' file, which names its commit.
    #[test]
    fn the_vendored_file_names_its_tui_themes_commit() {
        let first = VENDORED.lines().next().unwrap();
        let words: Vec<&str> = first.split(' ').collect();
        assert_eq!(words.len(), 4, "{first}");
        assert_eq!(words[..2], ["#", "tui-themes"]);
        assert!(
            words[2].len() == 40 && words[2].chars().all(|c| c.is_ascii_hexdigit()),
            "{first}"
        );
        assert_eq!(parse(VENDORED).map(|themes| themes.len()), Ok(37));
    }

    #[test]
    fn a_palette_theme_takes_its_colors_in_the_order_of_the_slots() {
        let themes = parse(&nord(str::to_owned)).unwrap();
        assert_eq!(
            themes,
            [Entry {
                id: "nord".to_owned(),
                name: "Nord".to_owned(),
                group: ThemeGroup::Dark,
                source: Source::Palette(
                    [0x2e_34_40, 0x43_4c_5e, 0xd8_de_e9, 0x4c_56_6a, 0x88_c0_d0],
                    [
                        0xbf_61_6a, 0xd0_87_70, 0xeb_cb_8b, 0xa3_be_8c, 0x81_a1_c1, 0xb4_8e_ad
                    ],
                ),
            }]
        );
    }

    #[test]
    fn a_terminal_theme_has_no_palette() {
        let text = "schema = 1\n[[theme]]\nid = \"terminal-dark\"\nname = \"Terminal Dark\"\n\
                    group = \"dark\"\nkind = \"terminal\"\n";
        let themes = parse(text).unwrap();
        assert_eq!(themes[0].source, Source::Terminal);
        assert_eq!(
            problem(&format!("{text}[theme.palette]\n")),
            "a terminal theme has no palette"
        );
        assert_eq!(
            problem(&format!("{text}[theme.extra]\n")),
            "a terminal theme has no palette"
        );
    }

    #[test]
    fn extra_hues_are_allowed_but_checked() {
        let with = |extra: &'static str| nord(move |text| format!("{text}[theme.extra]\n{extra}"));
        assert!(parse(&with("cyan = \"#88c0d0\"\npink = \"#b48ead\"\n")).is_ok());
        assert_eq!(
            problem(&with("cyan = \"teal\"\n")),
            "cyan is not #rrggbb in lower case"
        );
        assert_eq!(
            problem(&with("teal = \"#88c0d0\"\n")),
            "unknown color `teal`"
        );
        assert_eq!(
            problem(&nord(
                |text| text.replace("[theme.palette]", "extra = 1\n[theme.palette]")
            )),
            "`extra` is not a table"
        );
    }

    #[test]
    fn a_file_that_is_not_toml_says_where() {
        let error = parse("schema = 1\n\n[[theme]\n").expect_err("not TOML");
        assert!(
            matches!(&error, FormatError::Syntax { line: 3, message } if !message.is_empty()),
            "{error:?}"
        );
        assert!(error.to_string().starts_with("line 3: "));
    }

    #[test]
    fn a_file_needs_schema_1_and_a_theme() {
        assert_eq!(parse(""), Err(FormatError::Schema));
        assert_eq!(parse("schema = 2\n"), Err(FormatError::Schema));
        assert_eq!(parse("schema = 1\n"), Err(FormatError::NoThemes));
        assert_eq!(
            parse("schema = 1\ntheme = []\n"),
            Err(FormatError::NoThemes)
        );
        assert_eq!(
            FormatError::Theme {
                number: 2,
                problem: "no id".to_owned()
            }
            .to_string(),
            "theme 2: no id"
        );
    }

    #[test]
    fn a_theme_needs_its_keys() {
        for key in ["id", "name", "group", "origin", "license"] {
            let text = nord(|text| {
                text.lines()
                    .filter(|line| !line.starts_with(&format!("{key} =")))
                    .collect::<Vec<_>>()
                    .join("\n")
            });
            assert_eq!(problem(&text), format!("no {key}"));
        }
        assert_eq!(
            problem(&nord(|text| text.replace("\"Nord\"", "\" \""))),
            "no name"
        );
        assert_eq!(
            problem(&nord(
                |text| text.replace("[theme.palette]", "[theme.colors]")
            )),
            "unknown key `colors`"
        );
        assert_eq!(
            problem(&nord(
                |text| text.replace("[theme.palette]\n", "palette = 1\n[theme.x]\n")
            )),
            "unknown key `x`"
        );
        assert_eq!(
            problem(&nord(|text| {
                text.replace("[theme.palette]\n", "palette = 1\n")
                    .lines()
                    .filter(|line| !line.contains("= \"#"))
                    .collect::<Vec<_>>()
                    .join("\n")
            })),
            "no [theme.palette]"
        );
    }

    #[test]
    fn ids_are_lower_case_words_joined_by_hyphens() {
        for id in [
            "Nord",
            "nord-",
            "-nord",
            "nord--light",
            "nörd",
            "nord light",
        ] {
            assert_eq!(
                problem(&nord(|text| text.replace("\"nord\"", &format!("\"{id}\"")))),
                format!("id \"{id}\" is not lower case words joined by hyphens")
            );
        }
        assert!(parse(&nord(|text| text.replace("\"nord\"", "\"nord-2\""))).is_ok());
    }

    #[test]
    fn group_and_kind_take_only_their_values() {
        assert_eq!(
            problem(&nord(|text| text.replace("\"dark\"", "\"dim\""))),
            "group \"dim\" is neither \"dark\" nor \"light\""
        );
        let kind =
            |kind: &str| nord(|text| text.replace("group =", &format!("kind = {kind}\ngroup =")));
        assert!(parse(&kind("\"palette\"")).is_ok());
        assert_eq!(
            problem(&kind("\"ansi\"")),
            "kind \"ansi\" is neither \"palette\" nor \"terminal\""
        );
        assert_eq!(problem(&kind("1")), "no kind");
    }

    #[test]
    fn every_slot_is_a_lower_case_hex_color() {
        for slot in SLOTS {
            let without = nord(|text| {
                text.lines()
                    .filter(|line| !line.starts_with(&format!("{slot} =")))
                    .collect::<Vec<_>>()
                    .join("\n")
            });
            assert_eq!(problem(&without), format!("no {slot}"));
        }
        for wrong in [
            "\"#2E3440\"",
            "\"2e3440\"",
            "\"#2e344\"",
            "\"#2e34400\"",
            "\"#2e344g\"",
            "1",
        ] {
            assert_eq!(
                problem(&nord(|text| text.replace("\"#2e3440\"", wrong))),
                "background is not #rrggbb in lower case",
                "{wrong}"
            );
        }
        assert_eq!(
            problem(&nord(|text| format!("{text}cyan = \"#88c0d0\"\n"))),
            "unknown color `cyan`"
        );
    }

    // tui-themes' rules: the group follows the background, and text reads on the background
    // and the surface.
    #[test]
    fn a_palette_must_read_well_in_its_group() {
        assert_eq!(
            problem(&nord(|text| text.replace("\"dark\"", "\"light\""))),
            "its group is light but its background is dark"
        );
        assert_eq!(
            problem(&nord(|text| text
                .replace("\"dark\"", "\"light\"")
                .replace("\"#2e3440\"", "\"#ffffff\"")
                .replace("\"#d8dee9\"", "\"#000000\""))),
            "text on surface is 2.43:1, under 3:1"
        );
        assert_eq!(
            problem(&nord(|text| text.replace("\"#2e3440\"", "\"#ffffff\""))),
            "its group is dark but its background is light"
        );
        assert_eq!(
            problem(&nord(|text| text.replace("\"#d8dee9\"", "\"#6c768a\""))),
            "text on background is 2.73:1, under 4:1"
        );
        assert!((contrast(0x00_00_00, 0xff_ff_ff) - 21.0).abs() < 1e-9);
        assert!((luminance(0x80_80_80) - 0.215_861).abs() < 1e-6);
        assert!((luminance(0x0a_0a_0a) - 0.003_035).abs() < 1e-6);
    }
}

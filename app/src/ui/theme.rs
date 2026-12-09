//! How the UI looks: the icons it draws ([ui.md §7](../../../docs/specs/ui.md#7-icons-fr-ui-09-fr-ui-10))
//! and its color themes ([ui.md §3](../../../docs/specs/ui.md#3-themes-fr-ui-0608)).

mod colors;
mod icons;
mod oklch;
mod terminal_colors;
mod themes_file;
mod user_themes;

use std::path::Path;

pub use colors::{ColorSupport, Theme, ThemeChoice, ThemeGroup};
pub use icons::{Icon, IconSet, IconSetting, utf8_locale};
pub use terminal_colors::TerminalColors;
pub use user_themes::ThemeProblem;

/// Adds the user's own themes, the theme files in the `tui-themes` folder of `config_folder`, the
/// settings folder, to the themes to choose from, giving back what it left out. Called once, at
/// startup, before any theme is chosen (D-156).
///
/// # Panics
///
/// When called a second time.
#[must_use]
pub fn load_user_themes(config_folder: Option<&Path>) -> Vec<ThemeProblem> {
    let (themes, problems) = config_folder.map_or_default(|folder| {
        user_themes::read(&folder.join(user_themes::FOLDER), &colors::built_in())
    });
    colors::add_user_themes(themes);
    problems
}

#[cfg(test)]
mod tests {
    use super::*;

    // D-156: with no theme files the themes are the built-in ones. The only test that adds the
    // user's themes, which happens once.
    #[test]
    fn no_theme_files_add_no_themes() -> Result<(), std::io::Error> {
        let dir = tempfile::tempdir()?;
        assert_eq!(load_user_themes(Some(dir.path())), []);
        assert_eq!(ThemeChoice::all().count(), 37);
        Ok(())
    }
}

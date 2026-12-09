//! The user's own themes: the theme files in their `tui-themes` folder, which every app sharing
//! tui-themes reads, each left out with a problem when it cannot be used
//! ([reference/themes.md](../../../../docs/reference/themes.md#user-themes), D-156).

use std::{fs, io, path::Path};

use thiserror::Error;

use super::themes_file::{self, Entry, FormatError};

/// The folder of the user's theme files, under the settings folder of every app sharing
/// tui-themes.
pub(super) const FOLDER: &str = "tui-themes";

/// Why a theme file, or a theme in one, was left out (D-156).
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum ThemeProblem {
    /// The folder or file cannot be read.
    #[error("{file}: cannot read it: {reason}")]
    Unreadable {
        /// The file's name, or the folder's path.
        file: String,
        /// What the system reported.
        reason: String,
    },
    /// The file breaks a rule of the format, so none of its themes is used.
    #[error("{file}: {error}")]
    Format {
        /// The file's name.
        file: String,
        /// The rule it breaks.
        error: FormatError,
    },
    /// A theme has the id of a theme listed before it, which keeps it.
    #[error("{file}: the id \"{id}\" is taken")]
    Taken {
        /// The file's name.
        file: String,
        /// The theme's id.
        id: String,
    },
}

/// The themes of the `.toml` files in `folder`, by file name, then in each file's order, with
/// what was left out: a file that cannot be read or breaks the format, and a theme whose id one
/// of `built_in` or an earlier theme has. No folder is no themes.
pub(super) fn read(folder: &Path, built_in: &[Entry]) -> (Vec<Entry>, Vec<ThemeProblem>) {
    let mut themes = Vec::new();
    let mut problems = Vec::new();
    let mut files: Vec<_> = match fs::read_dir(folder) {
        Ok(listing) => listing
            .filter_map(Result::ok)
            .map(|entry| entry.path())
            .filter(|path| {
                path.extension()
                    .is_some_and(|extension| extension == "toml")
            })
            .collect(),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Vec::new(),
        Err(error) => {
            problems.push(ThemeProblem::Unreadable {
                file: folder.display().to_string(),
                reason: error.to_string(),
            });
            Vec::new()
        }
    };
    files.sort();
    for path in files {
        let file = path
            .file_name()
            .map_or_default(|name| name.to_string_lossy().into_owned());
        let parsed = fs::read_to_string(&path)
            .map_err(|error| ThemeProblem::Unreadable {
                file: file.clone(),
                reason: error.to_string(),
            })
            .and_then(|text| {
                themes_file::parse(&text).map_err(|error| ThemeProblem::Format {
                    file: file.clone(),
                    error,
                })
            });
        match parsed {
            Ok(entries) => {
                for entry in entries {
                    let taken = built_in
                        .iter()
                        .chain(&themes)
                        .any(|other| other.id == entry.id);
                    if taken {
                        problems.push(ThemeProblem::Taken {
                            file: file.clone(),
                            id: entry.id,
                        });
                    } else {
                        themes.push(entry);
                    }
                }
            }
            Err(problem) => problems.push(problem),
        }
    }
    (themes, problems)
}

#[cfg(test)]
mod tests {
    use std::{fmt::Write, fs};

    use super::*;
    use crate::ui::theme::colors::{Source, ThemeGroup};

    type TestResult = Result<(), Box<dyn std::error::Error>>;

    /// A theme file holding a dark theme for each of `ids`.
    fn file(ids: &[&str]) -> String {
        let mut text = String::from("schema = 1\n");
        for id in ids {
            write!(
                text,
                "[[theme]]\nid = \"{id}\"\nname = \"{id}\"\ngroup = \"dark\"\n\
                 origin = \"mine\"\nlicense = \"mine\"\n[theme.palette]\n\
                 background = \"#000000\"\nsurface = \"#222222\"\ntext = \"#eeeeee\"\n\
                 muted = \"#888888\"\naccent = \"#ffcc00\"\nred = \"#ff0000\"\n\
                 orange = \"#ff8800\"\nyellow = \"#ffff00\"\ngreen = \"#00ff00\"\n\
                 blue = \"#0088ff\"\nviolet = \"#8800ff\"\n"
            )
            .expect("a string takes any text");
        }
        text
    }

    fn ids(themes: &[Entry]) -> Vec<&str> {
        themes.iter().map(|theme| theme.id.as_str()).collect()
    }

    /// The built-in themes: one, `nord`.
    fn built_in() -> Vec<Entry> {
        vec![Entry {
            id: "nord".to_owned(),
            name: "Nord".to_owned(),
            group: ThemeGroup::Dark,
            source: Source::Terminal,
        }]
    }

    // D-156: no folder is no themes and nothing wrong.
    #[test]
    fn a_missing_folder_has_no_themes() -> TestResult {
        let dir = tempfile::tempdir()?;
        assert_eq!(
            read(&dir.path().join("none"), &built_in()),
            (vec![], vec![])
        );
        Ok(())
    }

    // D-156: the .toml files' themes, by file name, then in each file's order; other files are
    // not theme files.
    #[test]
    fn themes_come_by_file_name_then_in_each_files_order() -> TestResult {
        let dir = tempfile::tempdir()?;
        fs::write(dir.path().join("b.toml"), file(&["b-one", "b-two"]))?;
        fs::write(dir.path().join("a.toml"), file(&["a-one"]))?;
        fs::write(dir.path().join("notes.txt"), "not a theme")?;
        fs::write(dir.path().join("toml"), "not a theme")?;
        let (themes, problems) = read(dir.path(), &built_in());
        assert_eq!(ids(&themes), ["a-one", "b-one", "b-two"]);
        assert_eq!(problems, []);
        assert_eq!(themes[0].name, "a-one");
        assert!(matches!(themes[0].source, Source::Palette(..)));
        Ok(())
    }

    // D-156: a file that breaks the format is left out whole, and a theme whose id a built-in
    // or an earlier theme has is left out alone.
    #[test]
    fn what_cannot_be_used_is_left_out_with_a_problem() -> TestResult {
        let dir = tempfile::tempdir()?;
        fs::write(dir.path().join("a.toml"), file(&["mine", "nord"]))?;
        fs::write(dir.path().join("b.toml"), file(&["mine", "other"]))?;
        fs::write(dir.path().join("c.toml"), "schema = 2\n")?;
        fs::create_dir(dir.path().join("d.toml"))?;
        let (themes, problems) = read(dir.path(), &built_in());
        assert_eq!(ids(&themes), ["mine", "other"]);
        let problems: Vec<String> = problems.iter().map(ToString::to_string).collect();
        assert_eq!(problems.len(), 4, "{problems:?}");
        assert_eq!(
            problems[..3],
            [
                "a.toml: the id \"nord\" is taken",
                "b.toml: the id \"mine\" is taken",
                "c.toml: `schema` must be 1",
            ]
        );
        assert_eq!(
            problems[3]
                .split_once(": cannot read it: ")
                .map(|(file, _)| file),
            Some("d.toml")
        );
        Ok(())
    }

    // D-156: a folder that cannot be listed is reported by its path.
    #[test]
    fn a_folder_that_cannot_be_read_is_reported() -> TestResult {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("file");
        fs::write(&path, "")?;
        let (themes, problems) = read(&path, &built_in());
        assert_eq!(themes, []);
        assert!(
            matches!(&problems[..], [ThemeProblem::Unreadable { file, .. }] if *file == path.display().to_string()),
            "{problems:?}"
        );
        Ok(())
    }
}

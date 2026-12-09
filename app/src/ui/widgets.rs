//! Widgets that draw the core's view state ([ui.md §2](../../../docs/specs/ui.md#2-blocks)).

mod kept_lines;
mod wrap;

use std::{borrow::Cow, ops::Range, path::Path, rc::Rc};

use jiff::civil::Date;
use ratatui::{
    buffer::Buffer,
    layout::{Constraint, Layout, Rect},
    style::{Color, Style, Stylize},
    text::{Line, Span},
    widgets::{Block, Borders, Clear, Padding, Widget},
};

use unicode_segmentation::UnicodeSegmentation;

mod finder;

pub use finder::FinderPopup;
pub use kept_lines::KeptLines;
pub(super) use wrap::truncate;

use super::{
    effects::abbreviate_path,
    layout,
    theme::{Icon, IconSet, Theme},
};
use crate::{
    app::{
        Access, Command, CommandMenuView, Conversion, DatePromptView, DiffLine, Editor, MenuRow,
        NavigatorInput, Notice, PickerView, Row, SaveState, SettingsProblems, SpecialView,
        ViewGroup, commands::Group,
    },
    document::{
        Attachment, BlockKind, DateTag, Document, Flag, ItemId, TagColor, blocks,
        dates::{self, DateError},
        format::Typed,
        inline::{self, Format, Syntax},
    },
};

mod attachments;
mod keymap;
mod navigator;
mod node_editor;
mod quick_add;
mod quick_comment;
mod save_as;
mod settings;

pub use attachments::AttachmentsPanel;
pub use keymap::{KeymapDialog, SheetGroup};
pub use navigator::NavigatorPanel;
pub use node_editor::NodeEditorWindow;
pub use quick_add::QuickAddPanel;
pub use quick_comment::QuickCommentPanel;
pub use save_as::SaveAsPrompt;
pub use settings::SettingsWindow;

/// The outline: a gutter that marks the focused block, whose lines get a brighter background, and
/// the selected blocks, then each block, 2 columns of indent per level, a marker and the text,
/// with its date chips at the right edge of its first line. Text too long for its line wraps
/// under where it starts, or with wrap off ends in `…` on the one line (FR-UI-05); it stops
/// before the chips. A block being edited shows the text as typed instead, without chips, on one
/// line.
#[derive(Debug, Clone, Copy)]
pub struct OutlineView<'a> {
    rows: &'a [Row],
    today: Date,
    theme: &'a Theme,
    offset: usize,
    focused: Option<usize>,
    editor: Option<&'a Editor<'a>>,
    editor_scroll: usize,
    wrap: bool,
    icons: IconSet,
    kept: Option<&'a KeptLines>,
}

impl<'a> OutlineView<'a> {
    /// A view of `rows` on `today`, the local date, in `theme`, drawn from the top of its area
    /// with no row focused, wrap off and Nerd Font icons.
    #[must_use]
    pub fn new(rows: &'a [Row], today: Date, theme: &'a Theme) -> Self {
        Self {
            rows,
            today,
            theme,
            offset: 0,
            focused: None,
            editor: None,
            editor_scroll: 0,
            wrap: false,
            icons: IconSet::Nerd,
            kept: None,
        }
    }

    /// The same view of `rows` instead, such as the rows from the first one on screen.
    #[must_use]
    pub fn rows(self, rows: &'a [Row]) -> Self {
        Self { rows, ..self }
    }

    /// Starts drawing at screen line `offset` of the outline instead of its first line.
    #[must_use]
    pub fn offset(self, offset: usize) -> Self {
        Self { offset, ..self }
    }

    /// Marks row `index` in the gutter and gives it the current-line band (ui.md §2).
    #[must_use]
    pub fn focused(self, index: Option<usize>) -> Self {
        Self {
            focused: index,
            ..self
        }
    }

    /// Draws the block `editor` edits as its editor (FR-MODE-02).
    #[must_use]
    pub fn editor(self, editor: Option<&'a Editor<'a>>) -> Self {
        Self { editor, ..self }
    }

    /// Draws the editor's text scrolled on from `scroll` columns, as far as the last frame
    /// scrolled it (editing.md §2).
    #[must_use]
    pub fn editor_scroll(self, scroll: usize) -> Self {
        Self {
            editor_scroll: scroll,
            ..self
        }
    }

    /// Wraps text too long for its line when `wrap` is on, else ends it in `…` (FR-UI-05).
    #[must_use]
    pub fn wrap(self, wrap: bool) -> Self {
        Self { wrap, ..self }
    }

    /// Draws its markers and icons from `icons` (ui.md §7).
    #[must_use]
    pub fn icons(self, icons: IconSet) -> Self {
        Self { icons, ..self }
    }

    /// Lays rows out through `kept`, which keeps their lines from one frame to the next.
    #[must_use]
    pub fn kept(self, kept: &'a KeptLines) -> Self {
        Self {
            kept: Some(kept),
            ..self
        }
    }

    /// How many screen lines each row takes in an area `width` columns wide, the gutter
    /// included.
    #[must_use]
    pub fn heights(&self, width: u16) -> Vec<usize> {
        // Without wrapping, every row is one line, so none is laid out to measure it (N-PERF-02).
        if !self.wrap {
            return self
                .rows
                .iter()
                .map(|row| heading_height(row) + 1)
                .collect();
        }
        let width = usize::from(width.saturating_sub(GUTTER_WIDTH));
        self.blocks(width)
            .map(|(_, row, lines, _)| heading_height(row) + lines.len())
            .collect()
    }

    /// The row drawn on screen line `line` of an area `width` columns wide, counted as
    /// [`Widget::render`] draws from its offset, with whether column `column` there, counted
    /// from the area's left edge, shows the row's fold marker (FR-KEY-05, D-67).
    #[must_use]
    pub fn hit(&self, width: u16, line: usize, column: u16) -> Option<(usize, bool)> {
        let column = column.checked_sub(GUTTER_WIDTH).map(usize::from);
        let width = usize::from(width.saturating_sub(GUTTER_WIDTH));
        let mut line = self.offset.checked_add(line)?;
        for (index, row, lines, _) in self.blocks(width) {
            // A group's heading is not a row (D-80).
            line = line.checked_sub(heading_height(row))?;
            if line < lines.len() {
                let edited = self.editor.is_some_and(|editor| editor.id == row.id);
                let fold = !edited
                    && fold_marker(row, &lines, self.icons)
                        .zip(column)
                        .is_some_and(|((at, columns), column)| {
                            at == line && columns.contains(&column)
                        });
                return Some((index, fold));
            }
            line -= lines.len();
        }
        None
    }

    /// Each row with its index, its screen lines `width` columns wide and its chips.
    fn blocks(
        &self,
        width: usize,
    ) -> impl Iterator<Item = (usize, &'a Row, Rc<[Line<'a>]>, Line<'static>)> {
        self.rows.iter().enumerate().map(move |(index, row)| {
            if let Some(editor) = self.editor.filter(|editor| editor.id == row.id) {
                let line = editor_line(
                    row,
                    editor,
                    self.editor_scroll,
                    width,
                    self.icons,
                    self.theme,
                )
                .0;
                return (index, row, Rc::from([line]), Line::default());
            }
            let lay_out = || self.lay_out(row, width);
            let (lines, chips) = match self.kept {
                Some(kept) => kept.get(
                    row,
                    width,
                    (self.wrap, self.today, self.icons, *self.theme),
                    lay_out,
                ),
                None => lay_out(),
            };
            (index, row, lines, chips)
        })
    }

    /// The screen lines of `row` `width` columns wide and its chips.
    fn lay_out(&self, row: &Row, width: usize) -> (Rc<[Line<'static>]>, Line<'static>) {
        let chips = chips(row, self.today, self.icons, self.theme);
        let room = width.saturating_sub(chips.width());
        let (line, marks) = row_line(row, room, self.icons, self.theme);
        let lines = if self.wrap {
            wrap::wrap(&line, text_column(row, self.icons), room, width).into()
        } else {
            Rc::from([truncate_before(&line, marks, room)])
        };
        (lines, chips)
    }
}

impl Widget for OutlineView<'_> {
    fn render(self, area: Rect, buf: &mut Buffer) {
        let [gutter, text] = area.layout(&Layout::horizontal([
            Constraint::Length(GUTTER_WIDTH),
            Constraint::Fill(1),
        ]));
        // Rows of long blocks have many lines, so only those shown are gone through.
        let lines = self
            .blocks(usize::from(text.width))
            .flat_map(|(index, row, lines, chips)| {
                let mut chips = Some(chips);
                let heading: Rc<[Line]> =
                    heading_lines(row, self.today, self.icons, self.theme).into();
                let heading = (0..heading.len())
                    .map(move |at| (None, Rc::clone(&heading), at, Line::default()));
                heading.chain((0..lines.len()).map(move |at| {
                    (
                        Some((index, row)),
                        Rc::clone(&lines),
                        at,
                        chips.take().unwrap_or_default(),
                    )
                }))
            });
        for ((shown, lines, at, chips), (gutter_area, line_area)) in
            lines.skip(self.offset).zip(gutter.rows().zip(text.rows()))
        {
            let line = lines.get(at).cloned().unwrap_or_default();
            let Some((index, row)) = shown else {
                line.render(line_area, buf);
                continue;
            };
            let focused = Some(index) == self.focused;
            // The line patches its own styles over the band and the tint, so every foreground
            // color and modifier survives on the focused and colored rows.
            if focused {
                buf.set_style(gutter_area.union(line_area), current_line_style(self.theme));
            }
            if let Some(color) = row.color {
                let indent = u16::try_from(row.depth.saturating_mul(2)).unwrap_or(u16::MAX);
                let tinted = Rect {
                    x: line_area.x.saturating_add(indent),
                    width: line_area.width.saturating_sub(indent),
                    ..line_area
                };
                buf.set_style(
                    tinted,
                    Style::new()
                        .bg(self.theme.tint(color, focused))
                        .fg(self.theme.band_text),
                );
            }
            line.render(line_area, buf);
            chips.render(line_area, buf);
            if focused {
                let color = if self.editor.is_some() {
                    self.theme.accent
                } else {
                    self.theme.focus
                };
                Span::styled(FOCUS_MARKER, Style::new().fg(color)).render(gutter_area, buf);
            } else if row.selected {
                Span::styled(FOCUS_MARKER, selection_style(self.theme)).render(gutter_area, buf);
            }
        }
    }
}

/// How many screen lines the heading above `row` takes: none when it starts no group of a special
/// view, else the heading and a blank line above it unless it is the view's first (ui.md §2,
/// D-80).
#[must_use]
pub fn heading_height(row: &Row) -> usize {
    row.heading
        .map_or_default(|heading| 1 + usize::from(!heading.first))
}

/// The lines [`heading_height`] counts for `row` on `today` in `theme`: a blank line, then the
/// heading in bold without indent, naming its group with its icons from `icons`.
fn heading_lines(row: &Row, today: Date, icons: IconSet, theme: &Theme) -> Vec<Line<'static>> {
    let Some(heading) = row.heading else {
        return Vec::new();
    };
    let name = match heading.group {
        ViewGroup::Color(color) => Line::from(vec![
            Span::styled(Icon::Color.glyph(icons), Style::new().fg(theme.tag(color))),
            Span::raw(format!(" {}", color.name())),
        ]),
        ViewGroup::Day(day) => Line::raw(dates::day_heading(day, today)),
    };
    (!heading.first)
        .then(Line::default)
        .into_iter()
        .chain([name.bold()])
        .collect()
}

/// Columns left of the outline for the focus marker; the breadcrumbs start after it too, so the
/// root crumb lines up with top-level blocks (D-35).
pub const GUTTER_WIDTH: u16 = 2;

/// Marks the focused block in the gutter (D-30), in the primary color, or the accent while
/// editing, and dimmed, each selected one (ui.md §2); a half block, twice the width of the
/// quarter block it replaced (D-51).
const FOCUS_MARKER: &str = "▌";

/// The breadcrumb header for a view zoomed into the last of `crumbs`: the home icon of `icons`
/// (D-32), then each crumb, dropping crumbs from the left behind `…` until it fits in `width`
/// columns or only the last one is left (navigation §4). Bold, as the focused pane's header
/// (ui.md §1).
#[must_use]
pub fn breadcrumbs(crumbs: &[String], width: usize, icons: IconSet) -> Line<'static> {
    let (cut, shown) = shown_crumbs(crumbs, width, icons);
    let texts: Vec<Cow<'_, str>> = cut
        .then_some(Cow::Borrowed("…"))
        .into_iter()
        .chain(shown.into_iter().map(|(_, text)| text))
        .collect();
    Line::from(texts.join(CRUMB_SEPARATOR)).bold()
}

/// The depth of the crumb that column `column` of the breadcrumb header [`breadcrumbs`] draws
/// `width` columns wide with `icons` shows, the home icon being 0, if it shows one there rather than a separator, the
/// `…` or nothing (FR-KEY-05).
#[must_use]
pub fn crumb_at(crumbs: &[String], width: usize, icons: IconSet, column: usize) -> Option<usize> {
    let (cut, shown) = shown_crumbs(crumbs, width, icons);
    let separator = Span::raw(CRUMB_SEPARATOR).width();
    let mut start = if cut {
        Span::raw("…").width() + separator
    } else {
        0
    };
    for (depth, text) in shown {
        let end = start + Span::raw(text.as_ref()).width();
        if (start..end.min(width)).contains(&column) {
            return Some(depth);
        }
        start = end + separator;
    }
    None
}

/// Goes between the crumbs of the breadcrumb header.
const CRUMB_SEPARATOR: &str = " › ";

/// Whether the breadcrumb header for `crumbs` drops some from the left to fit in `width`
/// columns, and the crumbs it shows with their depths, the home icon of `icons` being 0, as
/// [`drawable`] draws them.
fn shown_crumbs(
    crumbs: &[String],
    width: usize,
    icons: IconSet,
) -> (bool, Vec<(usize, Cow<'_, str>)>) {
    let path: Vec<(usize, Cow<'_, str>)> = std::iter::once(Icon::Home.glyph(icons))
        .chain(crumbs.iter().map(String::as_str))
        .map(drawable)
        .enumerate()
        .collect();
    let separator = Span::raw(CRUMB_SEPARATOR).width();
    let line_width = |shown: &[(usize, Cow<'_, str>)], cut: bool| {
        shown
            .iter()
            .map(|(_, text)| Span::raw(text.as_ref()).width())
            .chain(cut.then(|| Span::raw("…").width()))
            .map(|text| text + separator)
            .sum::<usize>()
            .saturating_sub(separator)
    };
    let start = (0..path.len())
        .find(|&start| line_width(path.get(start..).unwrap_or_default(), start > 0) <= width)
        .unwrap_or(path.len().saturating_sub(1));
    (start > 0, path.get(start..).unwrap_or_default().to_vec())
}

/// The header of the special view `view` in place of breadcrumbs: its icon, as in the Navigator,
/// and its name, bold as the focused pane's header, then for Today the local date `today`, not
/// bold, as `, Oct 18, 2026` (navigation.md §7, ui.md §1, D-142).
#[must_use]
pub fn view_header(view: SpecialView, today: Date, icons: IconSet, theme: &Theme) -> Line<'static> {
    let mut header = Line::from_iter(
        view_title(view, icons, theme)
            .spans
            .into_iter()
            .map(Stylize::bold),
    );
    if view == SpecialView::Today {
        header.push_span(today.strftime(", %b %-d, %Y").to_string());
    }
    header
}

/// The icon of the special view `view`, as its Navigator entry, header, Go to command and Navigator
/// setting show it (ui.md §7, D-80).
#[must_use]
pub fn view_icon(view: SpecialView) -> Icon {
    match view {
        SpecialView::Today => Icon::Today,
        SpecialView::Upcoming => Icon::Upcoming,
        SpecialView::Overdue => Icon::Overdue,
        SpecialView::Colors => Icon::Colors,
        SpecialView::Logbook => Icon::Logbook,
        SpecialView::Starred => Icon::Star,
        SpecialView::Flagged => Icon::Flag,
    }
}

/// The style of the special view `view`'s icon in `theme`.
fn view_icon_style(view: SpecialView, theme: &Theme) -> Style {
    match view {
        SpecialView::Today | SpecialView::Starred => today_style(theme),
        SpecialView::Overdue => Style::new().fg(theme.overdue),
        SpecialView::Upcoming | SpecialView::Colors | SpecialView::Logbook => Style::new(),
        SpecialView::Flagged => flag_style(theme),
    }
}

/// The special view `view` as its Navigator entry and header name it: its icon from `icons` in its
/// style, then its name.
fn view_title(view: SpecialView, icons: IconSet, theme: &Theme) -> Line<'static> {
    Line::from(vec![
        Span::styled(view_icon(view).glyph(icons), view_icon_style(view, theme)),
        Span::raw(format!(" {}", view.name())),
    ])
}

/// `path` as the status line shows it in `room` columns: whole when it fits, else as much of its
/// end as fits behind `…`, in whole graphemes, so the file's name stays longest (ui.md §1).
#[must_use]
pub fn fitted_path(path: &str, room: usize) -> Cow<'_, str> {
    if Span::raw(path).width() <= room {
        return Cow::Borrowed(path);
    }
    let mut used = 1;
    let start = path
        .grapheme_indices(true)
        .rev()
        .take_while(|(_, grapheme)| {
            used += Span::raw(*grapheme).width();
            used <= room
        })
        .last()
        .map_or(path.len(), |(at, _)| at);
    Cow::Owned(format!("…{}", path.get(start..).unwrap_or_default()))
}

/// What the status line says after the file's path (ui.md §1, file-io.md §1–3): the unsaved icon
/// of `icons` while changes are unsaved, an error badge when the last save failed, `read-only`,
/// `not on disk` when the file was deleted or moved away, the question a failed save on quit
/// asks, and the current notice as [`notice_span`] words it, errors in `theme`'s colors.
#[must_use]
pub fn file_status(
    save: SaveState,
    access: Access,
    gone: bool,
    confirming_quit: bool,
    notice: Option<Span<'static>>,
    icons: IconSet,
    theme: &Theme,
) -> Vec<Span<'static>> {
    let unsaved = Icon::Unsaved.glyph(icons);
    let error_style = error_style(theme);
    let mut spans = match save {
        SaveState::Saved => Vec::new(),
        SaveState::Unsaved | SaveState::Failed { .. } => vec![Span::raw(format!(" {unsaved}"))],
    };
    // The question goes before the save error, which can be too long for the line, so a second
    // Ctrl+Q is never pressed unwarned (file-io.md §2).
    if confirming_quit {
        spans.push(Span::raw(" "));
        spans.push(Span::styled(
            "Ctrl+Q again quits without saving",
            Style::new().bold(),
        ));
    }
    if let SaveState::Failed { reason } = save {
        spans.push(Span::raw(if confirming_quit { " · " } else { " " }));
        spans.push(Span::styled(format!("save failed: {reason}"), error_style));
    }
    if access == Access::ReadOnly {
        spans.push(Span::raw(" · read-only"));
    }
    if gone {
        spans.push(Span::raw(" · not on disk"));
    }
    if let Some(notice) = notice {
        spans.push(Span::raw(" · "));
        spans.push(notice);
    }
    spans
}

/// The status line's words for `notice`, in `theme`'s colors when it is an error or warning. A
/// conflict copy's path reads `home` as `~` and, to keep the words in `room` columns, gives up
/// its start behind `…` as the file's path does, so its file name stays longest (ui.md §1).
#[must_use]
pub fn notice_span(
    notice: &Notice,
    home: Option<&Path>,
    room: usize,
    theme: &Theme,
) -> Span<'static> {
    let (error_style, warning_style) = (error_style(theme), warning_style(theme));
    let in_copy = |words: &str, copy: &Path| {
        let copy = abbreviate_path(copy, home);
        let room = room.saturating_sub(Span::raw(words).width());
        Span::raw(format!("{words}{}", fitted_path(&copy, room)))
    };
    match notice {
        Notice::BackupFailed { reason } => {
            Span::styled(format!("backup failed: {reason}"), warning_style)
        }
        Notice::ConfigProblems(SettingsProblems { file, problems }) => {
            Span::styled(format!("{file}: {}", problems.join("; ")), warning_style)
        }
        Notice::ReadOnly => Span::styled("cannot edit a read-only file", warning_style),
        Notice::TypedTag => Span::styled("Tags are set in Edit Node (e)", warning_style),
        Notice::TypedTagInNodeEditor => {
            Span::styled("Tags are set in the Tags rows below", warning_style)
        }
        Notice::EditFailed { reason } => {
            Span::styled(format!("edit failed: {reason}"), error_style)
        }
        Notice::Reloaded => Span::raw("Reloaded (changed on disk)"),
        Notice::KeptMine { copy } => in_copy("Kept mine; theirs is in ", copy),
        Notice::TookTheirs { copy } => in_copy("Took theirs; mine is in ", copy),
        Notice::ConflictCopyFailed { folder, reason } => {
            let place = folder.as_deref().map_or_else(String::new, |folder| {
                format!(" in {}", abbreviate_path(folder, home))
            });
            Span::styled(
                format!("conflict copy failed{place}: {reason}"),
                error_style,
            )
        }
        Notice::CannotTakeTheirs { reason } => {
            Span::styled(format!("cannot take theirs: {reason}"), error_style)
        }
        Notice::BlanksLifted => Span::raw("Empty lines at the end moved to the top level"),
        Notice::PlaceholderFilled => Span::raw("An empty line with blocks under it now reads …"),
        Notice::WhitespaceTrimmed => Span::raw("Spaces at the start of a line removed"),
        Notice::NotSections { skipped } => Span::styled(
            format!("Only text can be a section: {skipped} skipped"),
            warning_style,
        ),
        Notice::Bookmark { added: true } => Span::raw("Bookmarked"),
        Notice::Bookmark { added: false } => Span::raw("Bookmark removed"),
        Notice::NoInbox => Span::raw("No inbox project: use Select Inbox Project"),
        Notice::NoProjects => Span::raw("No projects"),
        Notice::Inbox {
            project: Some(project),
        } => Span::raw(format!("Inbox: {project}")),
        Notice::Inbox { project: None } => Span::raw("No inbox project now"),
        Notice::NoWeather => Span::raw("No weather in summer"),
        Notice::QuickAdded { project } => Span::raw(format!("Added to {project}")),
        Notice::CommentAdded => Span::raw("Comment added"),
        Notice::OpenUrlFailed { url, reason } => {
            Span::styled(format!("cannot open {url}: {reason}"), error_style)
        }
        Notice::Count { blocks, words } => {
            let plural = |n: usize, one: &str| match n {
                1 => format!("1 {one}"),
                n => format!("{n} {one}s"),
            };
            Span::raw(format!(
                "{}, {}",
                plural(*blocks, "block"),
                plural(*words, "word")
            ))
        }
    }
}

/// The widest and, with the diff, tallest the conflict prompt gets (ui.md §1).
const PROMPT_SIZE: (u16, u16) = (80, 20);

/// The conflict prompt (file-io.md §3): a box over the middle of the screen saying the file
/// changed on disk, with the keys of the three choices. Without the diff it says why: there are
/// unsaved changes, or else the file on disk is not UTF-8 (D-99). With the diff, the box is as
/// large as prompts get and lists the diff from line `scroll` on.
#[derive(Debug)]
pub struct ConflictPrompt<'a> {
    diff: Option<&'a [DiffLine]>,
    scroll: usize,
    unsaved: bool,
    theme: &'a Theme,
}

impl<'a> ConflictPrompt<'a> {
    /// The prompt in `theme`, showing `diff` from line `scroll` on when there is one, for a file
    /// with `unsaved` changes or without.
    #[must_use]
    pub fn new(
        diff: Option<&'a [DiffLine]>,
        scroll: usize,
        unsaved: bool,
        theme: &'a Theme,
    ) -> Self {
        Self {
            diff,
            scroll,
            unsaved,
            theme,
        }
    }

    /// How many diff lines fit at once when the prompt is drawn over `area`.
    #[must_use]
    pub fn diff_rows(area: Rect) -> usize {
        let inner = usize::from(area.height.min(PROMPT_SIZE.1).saturating_sub(3));
        inner.saturating_sub(prompt_keys("hide diff", inner_width(area)).len())
    }
}

/// The columns inside the conflict prompt's border when it is drawn over `area`.
fn inner_width(area: Rect) -> usize {
    usize::from(area.width.min(PROMPT_SIZE.0).saturating_sub(2))
}

/// The conflict prompt's keys, each with what it does, `toggle` saying what the diff's key does:
/// as many to a line `width` columns wide as fit between ` · `, and a key with more to say than
/// a line wrapped under itself, so that every key shows however narrow the prompt.
fn prompt_keys(toggle: &str, width: usize) -> Vec<Line<'static>> {
    const SEPARATOR: &str = " · ";
    let mut lines: Vec<Line<'static>> = Vec::new();
    for (key, does) in [
        ("Ctrl+K", "keep mine"),
        ("Ctrl+R", "take theirs"),
        ("Ctrl+L", toggle),
    ] {
        let choice = Line::from(vec![key.bold(), format!(" {does}").into()]);
        match lines.last_mut() {
            Some(line) if line.width() + Span::raw(SEPARATOR).width() + choice.width() <= width => {
                line.spans.push(SEPARATOR.into());
                line.spans.extend(choice.spans);
            }
            _ => lines.extend(wrap::wrap(&choice, 0, width, width)),
        }
    }
    lines
}

impl Widget for ConflictPrompt<'_> {
    fn render(self, area: Rect, buf: &mut Buffer) {
        let width = inner_width(area);
        let (top, toggle) = if self.diff.is_none() {
            let reason = if self.unsaved {
                "Your changes are not saved yet."
            } else {
                "The file on disk is not UTF-8, so it cannot be reloaded."
            };
            let reason = wrap::wrap(&Line::from(reason), 0, width, width);
            (reason, "show diff")
        } else {
            let legend = Line::from(vec![
                Span::styled("- on disk", disk_style(self.theme)),
                Span::raw("  "),
                Span::styled("+ yours", mine_style(self.theme)),
            ]);
            (vec![legend], "hide diff")
        };
        let keys = prompt_keys(toggle, width);
        let height = if self.diff.is_some() {
            PROMPT_SIZE.1
        } else {
            u16::try_from(top.len() + keys.len() + 2).unwrap_or(u16::MAX)
        };
        let area = area.centered(
            Constraint::Length(PROMPT_SIZE.0),
            Constraint::Length(height),
        );
        Clear.render(area, buf);
        let frame = Block::bordered().title(" The file changed on disk ");
        let inner = frame.inner(area);
        frame.render(area, buf);
        // The keys are the only way to learn how to answer, so they keep their rows first.
        let key_rows = u16::try_from(keys.len())
            .unwrap_or(u16::MAX)
            .min(inner.height);
        let [above, below] = inner.layout(&Layout::vertical([
            Constraint::Fill(1),
            Constraint::Length(key_rows),
        ]));
        let diff = self
            .diff
            .unwrap_or_default()
            .iter()
            .skip(self.scroll)
            .map(|line| diff_line(line, self.theme));
        for (line, row) in top.into_iter().chain(diff).zip(above.rows()) {
            line.render(row, buf);
        }
        for (line, row) in keys.into_iter().zip(below.rows()) {
            line.render(row, buf);
        }
    }
}

/// A popup over the outline ([ui.md §5](../../../docs/specs/ui.md#5-context-menu-fr-key-06)): a
/// box with a title listing lines, for a menu the entries the filter matches with the highlighted
/// one reversed and kept in view and the filter at the bottom once one is typed. It shows the
/// command menu (D-50), the context menu (FR-KEY-06), the color picker (FR-TAG-05) and the type
/// picker (FR-BLK-08).
#[derive(Debug)]
pub struct Popup {
    title: &'static str,
    /// The style of the border and title.
    frame: Style,
    entries: Vec<Line<'static>>,
    selected: usize,
    filter: String,
}

impl Popup {
    /// The command menu, titled "Commands:" in the accent color like its border, each entry
    /// after its icon and padded by 2 columns on each side, with a line across it between groups
    /// and `/` before its filter (D-50, D-54).
    #[must_use]
    pub fn commands(menu: &CommandMenuView, icons: IconSet, theme: &Theme) -> Self {
        let filter = if menu.filter.is_empty() {
            String::new()
        } else {
            format!("/{}", menu.filter)
        };
        Self::command_list(menu, |_| String::new(), filter, icons, theme)
    }

    /// The context menu: the command menu's box, with each command's keys as `keys` gives them
    /// right-aligned in the primary color, and its filter as typed (FR-KEY-06, ui.md §5).
    #[must_use]
    pub fn context_menu(
        menu: &CommandMenuView,
        keys: impl Fn(Command) -> String,
        icons: IconSet,
        theme: &Theme,
    ) -> Self {
        Self::command_list(menu, keys, menu.filter.to_owned(), icons, theme)
    }

    /// A menu of commands titled "Commands:" in the accent color like its border, each entry
    /// after its icon with what `keys` says of its command right-aligned 2 columns after the
    /// widest label, padded by 2 columns on each side, a line across it between groups and
    /// `filter` at the bottom, the icons drawn from `icons`.
    fn command_list(
        menu: &CommandMenuView,
        keys: impl Fn(Command) -> String,
        filter: String,
        icons: IconSet,
        theme: &Theme,
    ) -> Self {
        const PAD: &str = "  ";
        let title = "Commands:";
        let parts: Vec<Option<(Line<'static>, String)>> = menu
            .rows
            .iter()
            .map(|row| match row {
                MenuRow::Command { label, command } => {
                    let (icon, style) = command_icon(*command, theme);
                    let line = Line::from(vec![
                        Span::raw(PAD),
                        Span::styled(icon.glyph(icons), style),
                        Span::raw(format!(" {label}")),
                    ]);
                    Some((line, keys(*command)))
                }
                MenuRow::Divider => None,
            })
            .collect();
        let commands = || parts.iter().flatten();
        let labels = commands().map(|(line, _)| line.width()).max();
        let keys_width = commands()
            .map(|(_, keys)| Line::from(keys.as_str()).width())
            .max()
            .unwrap_or_default();
        let gap = if keys_width > 0 { PAD.len() } else { 0 };
        let columns = labels.unwrap_or_default() + gap + keys_width;
        let width = (columns + PAD.len()).max(Line::from(title).width());
        let entries = parts
            .into_iter()
            .enumerate()
            .map(|(index, part)| {
                let Some((mut line, keys)) = part else {
                    return Line::from("─".repeat(width)).dim();
                };
                let fill = columns.saturating_sub(line.width() + Line::from(keys.as_str()).width());
                line.push_span(" ".repeat(fill));
                line.push_span(Span::styled(keys, Style::new().fg(theme.primary)));
                line.push_span(PAD);
                if index == menu.selected {
                    line.reversed()
                } else {
                    line
                }
            })
            .collect();
        Self {
            title,
            frame: Style::new().fg(theme.accent),
            entries,
            selected: menu.selected,
            filter,
        }
    }

    /// The color picker, titled "Color:", each color's name in that color after its icon and
    /// its number, which chooses it (D-48).
    #[must_use]
    pub fn colors(picker: &PickerView<Option<TagColor>>, icons: IconSet, theme: &Theme) -> Self {
        let names: Vec<(String, Style)> = picker
            .entries
            .iter()
            .map(|&(color, name)| {
                let (icon, style) = command_icon(Command::SetColor(color), theme);
                let number =
                    color.map_or_else(|| " ".to_owned(), |color| color.number().to_string());
                (format!("{} {number} {name}", icon.glyph(icons)), style)
            })
            .collect();
        let names = names.iter().map(|(name, style)| (name.as_str(), *style));
        Self {
            title: "Color:",
            frame: Style::new(),
            entries: entries(names, picker.selected),
            selected: picker.selected,
            filter: picker.filter.to_owned(),
        }
    }

    /// The type picker, titled "Node type:", each type after its icon (FR-BLK-08).
    #[must_use]
    pub fn block_types(picker: &PickerView<Conversion>, icons: IconSet) -> Self {
        let names: Vec<String> = picker
            .entries
            .iter()
            .map(|&(conversion, name)| {
                let icon = match conversion {
                    Conversion::To(Typed::Project) => Icon::Project,
                    Conversion::To(Typed::Task) => Icon::Task,
                    Conversion::To(Typed::Text) | Conversion::Section(false) => Icon::Note,
                    Conversion::To(Typed::Section) | Conversion::Section(true) => Icon::Section,
                };
                format!("{} {name}", icon.glyph(icons))
            })
            .collect();
        let names = names.iter().map(|name| (name.as_str(), Style::new()));
        Self {
            title: "Node type:",
            frame: Style::new(),
            entries: entries(names, picker.selected),
            selected: picker.selected,
            filter: picker.filter.to_owned(),
        }
    }

    /// The popup's width and height: its widest entry or its title, which is wider than any
    /// filter that matches an entry, and a line per entry, with the border.
    #[must_use]
    pub fn size(&self) -> (u16, u16) {
        let widest = self
            .entries
            .iter()
            .map(Line::width)
            .chain([Line::from(self.title).width()])
            .max()
            .unwrap_or_default();
        let width = u16::try_from(widest).unwrap_or(u16::MAX).saturating_add(2);
        let height = u16::try_from(self.entries.len())
            .unwrap_or(u16::MAX)
            .saturating_add(2);
        (width, height)
    }
}

/// The icon of the command menu's entry for `command`, in its style: the colors of the matching
/// chips and icons of the outline (D-46, D-47), a color entry in its color, and a command without
/// an icon of its own the generic one (D-54); also Go to Command's. Colors are `theme`'s.
#[must_use]
pub fn command_icon(command: Command, theme: &Theme) -> (Icon, Style) {
    let plain = |icon| (icon, Style::new());
    let date = |tag| match tag {
        DateTag::Start => (Icon::Start, start_style(theme)),
        DateTag::Due => (Icon::Due, due_style(theme)),
    };
    match command {
        Command::Retype(Typed::Project) | Command::GoToProject => plain(Icon::Project),
        Command::Retype(Typed::Task) => plain(Icon::Task),
        Command::Retype(Typed::Text) => plain(Icon::Note),
        Command::Retype(Typed::Section) => plain(Icon::Section),
        Command::ToggleFlag(Flag::Star) => (Icon::Star, today_style(theme)),
        Command::GoToView(view) => (view_icon(view), view_icon_style(view, theme)),
        Command::ToggleFlag(Flag::Bookmark) => (Icon::Bookmark, bookmark_style(theme)),
        Command::ToggleFlag(Flag::Flagged) => (Icon::Flag, flag_style(theme)),
        Command::OpenDatePrompt(tag) | Command::ChangeDate(tag, _) | Command::ClearDate(tag) => {
            date(tag)
        }
        Command::ToggleDone => plain(Icon::Complete),
        Command::SetColor(Some(color)) => (Icon::Color, Style::new().fg(theme.tag(color))),
        Command::SetColor(None) | Command::ChooseTheme => plain(Icon::Color),
        Command::OpenSettings => plain(Icon::Settings),
        Command::Navigator(NavigatorInput::GoToInbox)
        | Command::SelectInbox
        | Command::ResetInbox => plain(Icon::Inbox),
        Command::QuickAdd => plain(Icon::QuickAdd),
        Command::SetAnimations(_) => plain(Icon::Animations),
        Command::StartWeather => plain(Icon::Weather),
        Command::EditNode => plain(Icon::Edit),
        Command::OpenAttachments => plain(Icon::NoteAttachment),
        Command::QuickComment => plain(Icon::Comments),
        Command::OpenUrl => plain(Icon::Link),
        Command::Duplicate => plain(Icon::Duplicate),
        Command::Delete => plain(Icon::Delete),
        _ => plain(Icon::Command),
    }
}

/// The icon of an attachment of kind `kind` (FR-ATT-02).
#[must_use]
pub fn attachment_icon(kind: Attachment) -> Icon {
    match kind {
        Attachment::Note => Icon::NoteAttachment,
        Attachment::Comments => Icon::Comments,
    }
}

/// The icon of block `id` of `document` in the finders: its type's, as the type picker shows it,
/// but a task's marker, done or not, as the outline draws it (D-59, D-70), or for the document
/// root, which is no block, the home icon (D-32).
#[must_use]
pub fn block_icon(document: &Document, id: ItemId) -> (Icon, Style) {
    let icon = blocks::block(document, id).map_or(Icon::Home, |block| match block.kind() {
        BlockKind::Project => Icon::Project,
        BlockKind::Task if block.done() => Icon::DoneTask,
        BlockKind::Task => Icon::TaskMarker,
        BlockKind::Text if block.section() => Icon::Section,
        BlockKind::Text => Icon::Note,
    });
    (icon, Style::new())
}

/// The style of block `id`'s icon and text in the finders in `theme`: a bookmarked block's in the primary
/// color, as the Navigator marks bookmarks (D-70), any other's plain.
#[must_use]
pub fn block_text_style(document: &Document, id: ItemId, theme: &Theme) -> Style {
    if blocks::block(document, id).is_some_and(|block| block.bookmark()) {
        bookmark_style(theme)
    } else {
        Style::new()
    }
}

/// A menu's entry lines: each name padded by a space and in its style, the one at `selected`
/// reversed.
fn entries<'a>(
    names: impl Iterator<Item = (&'a str, Style)>,
    selected: usize,
) -> Vec<Line<'static>> {
    names
        .enumerate()
        .map(|(index, (name, style))| {
            let line = Line::styled(format!(" {name} "), style);
            if index == selected {
                line.reversed()
            } else {
                line
            }
        })
        .collect()
}

impl Widget for Popup {
    fn render(self, area: Rect, buf: &mut Buffer) {
        Clear.render(area, buf);
        let frame = Block::bordered()
            .border_style(self.frame)
            .title_style(self.frame)
            .title(self.title)
            .title_bottom(self.filter);
        let inner = frame.inner(area);
        frame.render(area, buf);
        let height = usize::from(inner.height);
        let offset = layout::scroll_offset(
            0,
            self.selected..self.selected + 1,
            height,
            self.entries.len(),
        );
        for (line, row) in self.entries.into_iter().skip(offset).zip(inner.rows()) {
            buf.set_style(row, line.style);
            line.render(row, buf);
        }
    }
}

/// What the terminal has shown of its keyboard, which the shortcuts panel notes (ui.md §4,
/// [keybindings.md §1](../../../docs/specs/keybindings.md#1-terminal-constraints)).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Keyboard {
    /// Whether the kitty keyboard protocol is active.
    pub kitty: bool,
    /// Whether a key with `Alt` has arrived, which on macOS takes a terminal setting.
    pub alt_seen: bool,
}

/// A group of the shortcuts panel: its heading and each intent's name with how its keys read.
pub type ShortcutGroup = (Group, Vec<(Cow<'static, str>, String)>);

/// The shortcuts panel in the secondary sidebar ([ui.md §4](../../../docs/specs/ui.md#4-shortcuts-panel-fr-key-04),
/// FR-KEY-04, D-28): titled "Shortcuts" beside a rule down its left edge, each group's name in
/// the headers color over its commands, each command's name with its keys at the right in the
/// primary color, scrolled, with a `↑ more` line first while lines are hidden above and a
/// `↓ more` line last while lines are hidden below, each with the keys that scroll that way
/// (D-55), and below it what the keyboard reports: how to send `Alt` on macOS until an `Alt` key
/// arrives, and whether the kitty protocol is on; and while Nerd Font icons are drawn, how to turn
/// them off (ui.md §7).
#[derive(Debug)]
pub struct ShortcutsPanel<'a> {
    groups: &'a [ShortcutGroup],
    keyboard: Keyboard,
    icons: IconSet,
    theme: &'a Theme,
    scroll: usize,
    keys: [&'a str; 2],
}

/// Which list lines a panel shows: from the first line on, as many as there is room for, and
/// whether lines are hidden above and below.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Window {
    first: usize,
    shown: usize,
    above: bool,
    below: bool,
}

impl<'a> ShortcutsPanel<'a> {
    /// The panel in `theme` listing `groups`, each intent's name with how its keys read, from the top,
    /// noting what `keyboard` reports and how to turn off the `icons` drawn.
    #[must_use]
    pub fn new(
        groups: &'a [ShortcutGroup],
        keyboard: Keyboard,
        icons: IconSet,
        theme: &'a Theme,
    ) -> Self {
        Self {
            groups,
            keyboard,
            icons,
            theme,
            scroll: 0,
            keys: ["", ""],
        }
    }

    /// The panel with its list scrolled `scroll` lines down, as far as the list goes, its
    /// `↑ more` and `↓ more` lines naming `keys`: the keys that scroll up and down, empty where
    /// none does.
    #[must_use]
    pub fn scrolled(self, scroll: usize, keys: [&'a str; 2]) -> Self {
        Self {
            scroll,
            keys,
            ..self
        }
    }

    /// How far the list scrolls when the panel is drawn over `area`, and how many lines a page
    /// scrolls: the lines shown between the `↑ more` and `↓ more` lines, at least one.
    #[must_use]
    pub fn scroll_range(&self, area: Rect) -> (usize, usize) {
        let height = usize::from(self.list(area).height);
        let last = self.window(height, usize::MAX).first;
        (last, height.saturating_sub(2).max(1))
    }

    /// The list's area when the panel is drawn over `area`: inside the frame, above the notes.
    fn list(&self, area: Rect) -> Rect {
        let height = u16::try_from(self.notes().len()).unwrap_or(u16::MAX);
        let [list, _] = self.frame().inner(area).layout(&Layout::vertical([
            Constraint::Fill(1),
            Constraint::Length(height),
        ]));
        list
    }

    /// The lines a list `height` lines tall shows scrolled `scroll` lines down, as far as the
    /// list goes: all of them when they fit, else as many as fit beside the `more` lines.
    fn window(&self, height: usize, scroll: usize) -> Window {
        let lines = self.rows().len();
        if lines <= height {
            return Window {
                first: 0,
                shown: lines,
                above: false,
                below: false,
            };
        }
        // At the end the `↑ more` line takes a row and the last lines take the rest.
        let first = scroll.min(lines - height.saturating_sub(1));
        let above = first > 0;
        let below = first + height.saturating_sub(1) < lines;
        Window {
            first,
            shown: height.saturating_sub(usize::from(above) + usize::from(below)),
            above,
            below,
        }
    }

    /// The panel's frame: a rule down its left edge, its title and padding.
    fn frame(&self) -> Block<'static> {
        Block::new()
            .borders(Borders::LEFT)
            .border_style(rule_style(self.theme))
            .padding(Padding::horizontal(1))
            .title(Line::from("Shortcuts").bold())
    }

    /// The list's rows: each group's name, then each of its commands' names with their keys.
    fn rows(&self) -> Vec<(Line<'static>, Line<'static>)> {
        let mut rows = Vec::new();
        for (group, entries) in self.groups {
            rows.push((
                Line::styled(group.name(), Style::new().fg(self.theme.headers).bold()),
                Line::default(),
            ));
            for (name, keys) in entries {
                rows.push((
                    Line::from(format!(" {name}")),
                    Line::styled(keys.clone(), Style::new().fg(self.theme.primary)),
                ));
            }
        }
        rows
    }

    /// The row saying more lines are hidden, `↑` above or `↓` below, with the keys that show them.
    fn more(&self, arrow: &str, keys: &str) -> (Line<'static>, Line<'static>) {
        (
            Line::from(format!("{arrow} more")).dim(),
            Line::styled(keys.to_owned(), Style::new().fg(self.theme.primary)),
        )
    }

    /// The notes under the list, after a blank line.
    fn notes(&self) -> Vec<Line<'static>> {
        let mut notes = vec![Line::default()];
        if !self.keyboard.alt_seen {
            notes.push(Line::from("No Alt key seen yet: on macOS"));
            notes.push(Line::from("set Option as Meta or Esc+"));
        }
        let kitty = if self.keyboard.kitty { "on" } else { "off" };
        notes.push(Line::from(format!("Kitty keyboard protocol: {kitty}")));
        // The app cannot tell whether the font has the glyphs, so it says how to do without them.
        if self.icons == IconSet::Nerd {
            notes.push(Line::from("Icons drawn as boxes? Set"));
            notes.push(Line::from("icons = \"none\" in config.toml"));
        }
        notes.into_iter().map(Line::dim).collect()
    }
}

impl Widget for ShortcutsPanel<'_> {
    fn render(self, area: Rect, buf: &mut Buffer) {
        Clear.render(area, buf);
        let frame = self.frame();
        let inner = frame.inner(area);
        frame.render(area, buf);
        let list = self.list(area);
        let window = self.window(usize::from(list.height), self.scroll);
        let [up, down] = self.keys;
        let rows = window
            .above
            .then(|| self.more("↑", up))
            .into_iter()
            .chain(
                self.rows()
                    .into_iter()
                    .skip(window.first)
                    .take(window.shown),
            )
            .chain(window.below.then(|| self.more("↓", down)));
        for ((name, keys), row) in rows.zip(list.rows()) {
            let width = u16::try_from(keys.width()).unwrap_or(u16::MAX);
            let [name_area, keys_area] = row.layout(
                &Layout::horizontal([Constraint::Fill(1), Constraint::Length(width)]).spacing(1),
            );
            wrap::truncate(&name, usize::from(name_area.width)).render(name_area, buf);
            keys.right_aligned().render(keys_area, buf);
        }
        let footer = inner.rows().skip(usize::from(list.height));
        for (note, row) in self.notes().into_iter().zip(footer) {
            note.render(row, buf);
        }
    }
}

/// The date prompt ([editing.md §5](../../../docs/specs/editing.md#5-block-commands), ui.md §1):
/// a panel across the bottom of the screen, its border and title, the date it sets, in the
/// accent color, holding the text as typed with the selection reversed and, below it, what
/// `Enter` does: set the date the text resolves to, remove the date, or nothing, saying why the
/// text is not a date (D-54).
#[derive(Debug)]
pub struct DatePromptPanel<'a> {
    prompt: &'a DatePromptView<'a>,
    theme: &'a Theme,
    scroll: usize,
}

impl<'a> DatePromptPanel<'a> {
    /// The panel's height, the border included.
    pub const HEIGHT: u16 = 4;

    /// The panel showing `prompt` in `theme`.
    #[must_use]
    pub fn new(prompt: &'a DatePromptView<'a>, theme: &'a Theme) -> Self {
        Self {
            prompt,
            theme,
            scroll: 0,
        }
    }

    /// The panel with its text scrolled on from `scroll` columns, as far as the last frame
    /// scrolled it (editing.md §2).
    #[must_use]
    pub fn text_scroll(self, scroll: usize) -> Self {
        Self { scroll, ..self }
    }

    /// The caret's cell when the panel is drawn over `area`, on the text's line, the first inside
    /// the border, and how far the text is scrolled.
    #[must_use]
    pub fn caret(&self, area: Rect) -> ((u16, u16), usize) {
        let inner = Block::bordered().inner(area);
        let (_, caret) = self.input(inner.width);
        let x = u16::try_from(caret.column)
            .unwrap_or(u16::MAX)
            .min(inner.width.saturating_sub(1));
        ((inner.x.saturating_add(x), inner.y), caret.scroll)
    }

    /// The text after a space, `width` columns wide, and where the caret is on it.
    fn input(&self, width: u16) -> (Line<'a>, Caret) {
        let field = Field {
            text: self.prompt.text,
            caret: self.prompt.caret,
            selection: self.prompt.selection.clone(),
            scroll: self.scroll,
        };
        let (spans, caret) = field.spans(Style::new(), 1, usize::from(width));
        let mut line = Line::from(" ");
        line.spans.extend(spans);
        (line, caret)
    }

    /// What `Enter` does with the text: set the date, remove it, or nothing, quoting where the
    /// text stops being a date.
    fn preview(&self) -> Line<'static> {
        match self.prompt.date {
            Ok(Some(date)) => Line::from(format!(" {}", date.strftime("%a %-d %b %Y"))),
            Ok(None) | Err(DateError::Empty) => {
                Line::styled(" No date: Enter removes it", Style::new().dim())
            }
            Err(error) => Line::styled(
                format!(" {}", not_a_date(self.prompt.text, error)),
                error_style(self.theme),
            ),
        }
    }
}

/// Why `text` is no date, quoting where it stops being one; the date prompt and the Edit Node
/// dialog's date fields say it alike (editing.md §5, §7).
fn not_a_date(text: &str, error: DateError) -> String {
    let from = |offset: usize| text.get(offset..).unwrap_or_default();
    match error {
        DateError::Unexpected { offset } if !from(offset).is_empty() => {
            format!("Not a date from “{}”", from(offset))
        }
        DateError::Empty | DateError::Unexpected { .. } => {
            "Not a date: something is missing".to_owned()
        }
        DateError::NoSuchDay { offset } => format!("No such day: “{}”", from(offset)),
        DateError::OutOfRange { .. } => "Out of range".to_owned(),
    }
}

impl Widget for DatePromptPanel<'_> {
    fn render(self, area: Rect, buf: &mut Buffer) {
        Clear.render(area, buf);
        let title = match self.prompt.tag {
            DateTag::Start => " Start date ",
            DateTag::Due => " Due date ",
        };
        let accent = Style::new().fg(self.theme.accent);
        let frame = Block::bordered()
            .border_style(accent)
            .title_style(accent)
            .title(title);
        let inner = frame.inner(area);
        frame.render(area, buf);
        let [input, preview] = inner.layout(&Layout::vertical([
            Constraint::Length(1),
            Constraint::Length(1),
        ]));
        self.input(input.width).0.render(input, buf);
        self.preview().render(preview, buf);
    }
}

/// One line of the diff, marked and colored by the version it is in, with each tab of its
/// indentation drawn as 2 columns like a level of the outline.
fn diff_line(line: &DiffLine, theme: &Theme) -> Line<'static> {
    let shown = |text: &str| text.replace('\t', "  ");
    match line {
        DiffLine::Same(text) => Line::from(format!("  {}", shown(text))),
        DiffLine::Disk(text) => Line::styled(format!("- {}", shown(text)), disk_style(theme)),
        DiffLine::Mine(text) => Line::styled(format!("+ {}", shown(text)), mine_style(theme)),
        DiffLine::Gap => Line::styled("⋯", rule_style(theme)),
    }
}

/// Lines only the file on disk has: red, as due dates.
fn disk_style(theme: &Theme) -> Style {
    Style::new().fg(theme.due)
}

/// Lines only the local version has: green, as start dates.
fn mine_style(theme: &Theme) -> Style {
    Style::new().fg(theme.start)
}

/// The spans of `row`'s text in `style` with its formatting applied over it, the delimiters
/// hidden. Only links, the whole text of a row with `@url` included, take a color of their own,
/// underlined in the link color (D-45); the rest keeps the row's color and only adds modifiers
/// (D-49): a heading bold, level 1 also underlined; bold; and code dimmed (FR-FMT-01,
/// FR-FMT-03).
fn formatted<'a>(row: &'a Row, style: Style, theme: &Theme) -> impl Iterator<Item = Span<'a>> {
    let link_color = theme.link;
    inline::runs(&row.text, Syntax::of(row.kind))
        .into_iter()
        .map(move |run| {
            let format = Format {
                link: run.format.link || row.url,
                ..run.format
            };
            Span::styled(drawable(run.text), run_style(format, style, link_color))
        })
}

/// `style` with a run's formatting `format` over it: a heading bold, level 1 also underlined;
/// bold; italic; code dimmed; and a link underlined in `link_color` (FR-FMT-01, FR-FMT-03, D-45,
/// D-49).
pub(super) fn run_style(format: Format, style: Style, link_color: Color) -> Style {
    let Format {
        bold,
        code,
        italic,
        link,
        heading,
    } = format;
    let mut style = style;
    if let Some(level) = heading {
        style = style.bold();
        if level == 1 {
            style = style.underlined();
        }
    }
    if bold {
        style = style.bold();
    }
    if italic {
        style = style.italic();
    }
    if code {
        style = style.dim();
    }
    if link {
        style = style.underlined().fg(link_color);
    }
    style
}

/// `text` as the buffer can draw it: a tab shows as a space, the one column its width counts,
/// where the buffer would skip it as a control character and run the words it separates together.
pub(super) fn drawable(text: &str) -> Cow<'_, str> {
    if text.contains('\t') {
        Cow::Owned(text.replace('\t', " "))
    } else {
        Cow::Borrowed(text)
    }
}

/// The screen line of one block, `width` columns wide: indented 2 columns per level of depth
/// whatever its type, then the marker of a task, then the text with its inline formatting
/// (D-31, FR-FMT-01), or a titled divider's title centered in its rule (D-76), then the
/// `@flag` flag in red (D-91), the `@star` star and the bookmark icon, each after a space (D-47),
/// dimmed with a done block or one inside it. A collapsed block with children shows
/// its fold marker after them (ui.md §2, D-67), and an entry of the Today view the path of the
/// blocks above it, dimmed (navigation.md §7). The zoom title is drawn like its block, in bold
/// (D-34). Markers and icons come from `icons`, colors from `theme`. Returns the line with the
/// spans of the flag, star and bookmark.
fn row_line<'a>(
    row: &'a Row,
    width: usize,
    icons: IconSet,
    theme: &Theme,
) -> (Line<'a>, Range<usize>) {
    let (mut line, style) = lead(row, icons, theme);
    let before_title = line.spans.len();
    let title = row
        .divider
        .then(|| blocks::divider_title(&row.text))
        .flatten()
        .filter(|title| !title.is_empty());
    match row.kind {
        _ if row.divider => {
            if let Some(title) = title {
                line.push_span(Span::styled(format!(" {}", drawable(title)), style));
            }
        }
        // TaskPaper marks a project with a trailing colon, which the display text drops.
        BlockKind::Project => {
            line.extend(formatted(row, style, theme));
            line.push_span(Span::styled(":", style));
        }
        BlockKind::Task | BlockKind::Text => line.extend(formatted(row, style, theme)),
    }
    let recede = |style: Style| {
        if row.done || row.inside_done {
            style.dim()
        } else {
            style
        }
    };
    let flag = row.flag.then(|| (Icon::Flag, flag_style(theme)));
    let star = row.starred.then(|| (Icon::Star, today_style(theme)));
    let bookmark = row
        .bookmark
        .then(|| (Icon::Bookmark, bookmark_style(theme)));
    let marks = [flag, star, bookmark];
    let marks_start = line.spans.len();
    for (icon, style) in marks.into_iter().flatten() {
        line.push_span(" ");
        line.push_span(Span::styled(icon.glyph(icons), recede(style)));
    }
    let mut marked = marks_start..line.spans.len();
    if let Some(fold) = fold(row, icons) {
        line.push_span(Span::styled(format!(" {fold}"), Style::new().dim()));
    }
    if !row.path.is_empty() {
        line.push_span(Span::styled(
            format!("  {}", drawable(&row.path.join(" › "))),
            Style::new().dim(),
        ));
    }
    if row.divider {
        if title.is_some() || marks.iter().any(Option::is_some) || row.hidden_tasks.is_some() {
            line.push_span(" ");
        }
        if title.is_some() {
            let half = width.saturating_sub(line.width()) / 2;
            line.spans.insert(
                before_title,
                Span::styled("─".repeat(half), divider_style(theme)),
            );
            marked = marked.start + 1..marked.end + 1;
        }
        line.push_span(rule(&line, width, theme));
    }
    (line, marked)
}

/// `line` cut to `columns` columns as [`wrap::truncate`] cuts it, but before its spans `kept`
/// when what comes before them is too wide, so they stay in view after its `…` (ui.md §2); what
/// follows them is cut. When `kept` alone leaves no room, `line` is cut as it is.
fn truncate_before(line: &Line, kept: Range<usize>, columns: usize) -> Line<'static> {
    let head: Vec<_> = line.spans.iter().take(kept.start).cloned().collect();
    let tail = line.spans.iter().skip(kept.start).take(kept.len());
    let room = columns.saturating_sub(tail.clone().map(Span::width).sum());
    if head.iter().map(Span::width).sum::<usize>() <= room || room == 0 {
        return wrap::truncate(line, columns);
    }
    let mut cut = wrap::truncate(&Line::from(head), room);
    cut.spans
        .extend(tail.map(|span| Span::styled(span.content.to_string(), span.style)));
    cut.style(line.style)
}

/// The fold marker of a collapsed `row` with children, drawn with `icons`: `▸ n` with the count of
/// open tasks it hides, or `▸` alone when it hides none (D-67).
fn fold(row: &Row, icons: IconSet) -> Option<String> {
    let glyph = Icon::Collapsed.glyph(icons);
    row.hidden_tasks.map(|tasks| match tasks {
        0 => glyph.to_owned(),
        tasks => format!("{glyph} {tasks}"),
    })
}

/// Where `lines`, `row`'s screen lines as drawn with `icons`, show its fold marker:
/// the line and the columns from the `▸` to the count's last digit, if the marker is drawn whole on
/// one line. It is the last thing drawn of a row but a divider's rule, so it is found from the end,
/// where a row cut short shows `…` instead.
fn fold_marker(row: &Row, lines: &[Line], icons: IconSet) -> Option<(usize, Range<usize>)> {
    let marker = fold(row, icons)?;
    let (at, line) = lines
        .iter()
        .enumerate()
        .rev()
        .find(|(_, line)| !line.to_string().trim_end().is_empty())?;
    let text = line.to_string();
    let drawn = if row.divider {
        text.trim_end_matches(['─', ' '])
    } else {
        text.trim_end()
    };
    let before = drawn.strip_suffix(&marker)?;
    let start = Span::raw(before).width();
    Some((at, start..start + Span::raw(marker.as_str()).width()))
}

/// The chips of `row` on `today`, right-aligned, each after a space: its attachment icons in
/// the headers color (D-154), the comments icon with their count (attachments.md §2), then
/// its start date in green and its due date in red, each as its icon and the date named relative
/// to `today`, such as `tomorrow` (D-46); an overdue date has its own icon and is reversed. All are dimmed with a done
/// block or one inside it (ui.md §2, FR-TAG-03). The icons come from `icons`, colors from
/// `theme`.
fn chips(row: &Row, today: Date, icons: IconSet, theme: &Theme) -> Line<'static> {
    let receded = row.done || row.inside_done;
    let recede = |style: Style| if receded { style.dim() } else { style };
    let attachment = |mark: String| {
        [
            Span::raw(" "),
            Span::styled(mark, recede(Style::new().fg(theme.headers))),
        ]
    };
    let note = row
        .note
        .then(|| attachment(Icon::NoteAttachment.glyph(icons).to_owned()));
    let comments = (row.comments > 0)
        .then(|| attachment(format!("{} {}", Icon::Comments.glyph(icons), row.comments)));
    let chip = |icon: Icon, date: Date, style: Style| {
        [
            Span::raw(" "),
            Span::styled(
                format!("{} {}", icon.glyph(icons), dates::relative(date, today)),
                recede(style),
            ),
        ]
    };
    let due = |date| {
        if row.overdue(today) {
            chip(Icon::Overdue, date, overdue_style(theme))
        } else {
            chip(Icon::Due, date, due_style(theme))
        }
    };
    let spans: Vec<Span> = [
        note,
        comments,
        row.start
            .map(|date| chip(Icon::Start, date, start_style(theme))),
        row.due.map(due),
    ]
    .into_iter()
    .flatten()
    .flatten()
    .collect();
    Line::from(spans).right_aligned()
}

/// The `@star` star (FR-TAG-04) and the Today view's sun (D-88), in the yellow tag's color.
fn today_style(theme: &Theme) -> Style {
    Style::new().fg(theme.warning())
}

/// The `@flag` flag and the command menu's Toggle Flag, in the red of the color tags (D-91).
fn flag_style(theme: &Theme) -> Style {
    Style::new().fg(theme.tag(TagColor::Red))
}

/// The bookmark icon (D-47) and a bookmarked block's icon and text in the finders (D-70), in the primary
/// color.
fn bookmark_style(theme: &Theme) -> Style {
    Style::new().fg(theme.primary)
}

/// Start date chips (D-46).
fn start_style(theme: &Theme) -> Style {
    Style::new().fg(theme.start)
}

/// Due date chips (D-46).
fn due_style(theme: &Theme) -> Style {
    Style::new().fg(theme.due)
}

/// Overdue due date chips: bold and reversed, so they stand out from other due dates
/// (FR-TAG-03, D-46).
fn overdue_style(theme: &Theme) -> Style {
    Style::new().fg(theme.overdue).bold().reversed()
}

/// The column of `row`'s line where its text starts, after its indent and its marker from
/// `icons`.
#[must_use]
pub fn text_column(row: &Row, icons: IconSet) -> usize {
    let marker = marker(row).map_or(0, |marker| Span::raw(marker.glyph(icons)).width() + 1);
    row.depth * 2 + marker
}

/// What comes before `row`'s text: its indent, then its marker from `icons` and a space, styled
/// in `theme`; with the style of its text.
fn lead(row: &Row, icons: IconSet, theme: &Theme) -> (Line<'static>, Style) {
    let (marker_style, style) = row_style(row, theme);
    let mut line = Line::from(Span::raw("  ".repeat(row.depth)));
    if let Some(marker) = marker(row) {
        line.push_span(Span::styled(marker.glyph(icons), marker_style));
        line.push_span(Span::styled(" ", marker_style));
    }
    (line, style)
}

/// The marker of a block: a task's, done or not; other blocks have none (ui.md §2).
fn marker(row: &Row) -> Option<Icon> {
    match row.kind {
        BlockKind::Task if row.done => Some(Icon::DoneTask),
        BlockKind::Task => Some(Icon::TaskMarker),
        BlockKind::Project | BlockKind::Text => None,
    }
}

/// The style of a block's marker and of its text in `theme`, by its type and whether it is done
/// or inside a done block (ui.md §2).
fn row_style(row: &Row, theme: &Theme) -> (Style, Style) {
    let style = match row.kind {
        BlockKind::Project => Style::new().bold().fg(theme.primary),
        BlockKind::Task => Style::new(),
        BlockKind::Text if row.section => Style::new().bold().italic().fg(theme.headers),
        BlockKind::Text => Style::new().fg(theme.dim_text),
    };
    let style = if row.title { style.bold() } else { style };
    // A done block recedes and is struck through, and everything inside it recedes; markers
    // recede with their text (D-36, D-40).
    if row.done {
        (Style::new().dim(), style.dim().crossed_out())
    } else if row.inside_done {
        (Style::new().dim(), style.dim())
    } else {
        (Style::new(), style)
    }
}

/// The screen line of `row` while `editor` edits it, `width` columns wide, with its text scrolled
/// on from `scroll` columns, and where the caret is on it: the row's indent and marker from
/// `icons`, then the text with the selection reversed, styled as the row (FR-MODE-02). The text
/// scrolls by whole graphemes only as far as keeps the caret in view. Colors are `theme`'s.
#[must_use]
pub fn editor_line<'a>(
    row: &Row,
    editor: &'a Editor,
    scroll: usize,
    width: usize,
    icons: IconSet,
    theme: &Theme,
) -> (Line<'a>, Caret) {
    let (mut line, style) = lead(row, icons, theme);
    let field = Field {
        text: editor.text,
        caret: editor.caret,
        selection: editor.selection.clone(),
        scroll,
    };
    let (spans, caret) = field.spans(style, line.width(), width);
    line.spans.extend(spans);
    (line, caret)
}

/// The byte offset of `editor`'s text that column `column` of `row`'s screen line, `width`
/// columns wide, shows as [`editor_line`] draws it from `scroll` with `icons`, where a click there
/// puts the caret (FR-KEY-05): the first grapheme shown left of the text, the end right of it.
#[must_use]
pub fn editor_offset(
    row: &Row,
    editor: &Editor,
    scroll: usize,
    width: usize,
    icons: IconSet,
    column: usize,
) -> usize {
    let field = Field {
        text: editor.text,
        caret: editor.caret,
        selection: None,
        scroll,
    };
    field.offset_at(text_column(row, icons), width, column)
}

/// A text being typed, with its caret and selection as byte offsets, and how many columns its
/// text was scrolled left when last drawn.
struct Field<'a> {
    text: &'a str,
    caret: usize,
    selection: Option<Range<usize>>,
    scroll: usize,
}

/// Where a text field draws its caret: the column on its line, and how many columns its text is
/// scrolled left, which the next frame draws it from so that the text stays still while the
/// caret moves within view (editing.md §2).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Caret {
    /// The caret's column on the field's line.
    pub column: usize,
    /// How many columns of the text are scrolled off the left.
    pub scroll: usize,
}

impl<'a> Field<'a> {
    /// The text styled `style` with the selection reversed, for a line `width` columns wide on
    /// which it starts at column `start`, and where the caret is on that line. The text scrolls
    /// by whole graphemes, from where it was, only as far as keeps the caret in view.
    fn spans(&self, style: Style, start: usize, width: usize) -> (Vec<Span<'a>>, Caret) {
        let text = self.text;
        let selection = self.selection.clone().unwrap_or(self.caret..self.caret);
        let column = self.caret_column(start);
        let (from, scrolled) = self.scrolled(start, width);
        let local = |at: usize| at.min(text.len()).max(from);
        let selected = local(selection.start)..local(selection.end);
        let piece = |range: Range<usize>| drawable(text.get(range).unwrap_or_default());
        let spans = vec![
            Span::styled(piece(from..selected.start), style),
            Span::styled(piece(selected.clone()), style.reversed()),
            Span::styled(piece(selected.end..text.len()), style),
        ];
        let caret = Caret {
            column: column - scrolled,
            scroll: scrolled,
        };
        (spans, caret)
    }

    /// The caret's column on a line on which the text starts at column `start`, before any
    /// scrolling.
    fn caret_column(&self, start: usize) -> usize {
        start + Span::raw(self.text.get(..self.caret).unwrap_or_default()).width()
    }

    /// Where the text shown on a line `width` columns wide starting at column `start` begins,
    /// scrolled left by whole graphemes as little as keeps the caret in view from where it was
    /// scrolled, and no further than shows the end of the text: its byte offset and how many
    /// columns it scrolled past.
    fn scrolled(&self, start: usize, width: usize) -> (usize, usize) {
        // The caret takes a column of its own after the text before it.
        let caret = self.caret_column(start);
        let least = (caret + 1).saturating_sub(width);
        let end = (start + Span::raw(self.text).width() + 1).saturating_sub(width);
        let target = self.scroll.min(end).max(least);
        let (mut from, mut scrolled) = (0, 0);
        for (at, grapheme) in self.text.grapheme_indices(true) {
            if scrolled >= target || at >= self.caret {
                break;
            }
            from = at + grapheme.len();
            scrolled += Span::raw(grapheme).width();
        }
        (from, scrolled)
    }

    /// The byte offset of the grapheme drawn at column `column` of a line `width` columns wide
    /// on which the text starts at column `start`, as [`Field::spans`] draws it: the first one
    /// shown left of the text, the end of the text right of it.
    fn offset_at(&self, start: usize, width: usize, column: usize) -> usize {
        let (from, _) = self.scrolled(start, width);
        let mut left = start;
        for (at, grapheme) in self
            .text
            .get(from..)
            .unwrap_or_default()
            .grapheme_indices(true)
        {
            left += Span::raw(grapheme).width();
            if column < left {
                return from + at;
            }
        }
        self.text.len()
    }
}

/// A horizontal rule from the end of `line` to the right edge, very dim.
fn rule(line: &Line, width: usize, theme: &Theme) -> Span<'static> {
    Span::styled(
        "─".repeat(width.saturating_sub(line.width())),
        divider_style(theme),
    )
}

/// Divider blocks: the rule-lines color, dimmed further so they recede behind the header rule
/// (D-33).
fn divider_style(theme: &Theme) -> Style {
    rule_style(theme).dim()
}

/// Draws `count` in `style` at the right of `area` and returns what is left of `area` for the
/// text, a space short of the count (D-73).
pub(super) fn render_count(count: usize, style: Style, area: Rect, buf: &mut Buffer) -> Rect {
    let count = count.to_string();
    let [text, _, count_area] = area.layout(&Layout::horizontal([
        Constraint::Fill(1),
        Constraint::Length(1),
        Constraint::Length(u16::try_from(count.len()).expect("a usize has at most 20 digits")),
    ]));
    Span::styled(count, style).render(count_area, buf);
    text
}

/// Rule lines: dividers, the line under the header and between panes.
#[must_use]
pub fn rule_style(theme: &Theme) -> Style {
    Style::new().fg(theme.rule)
}

/// Errors, such as a failed save.
fn error_style(theme: &Theme) -> Style {
    Style::new().fg(theme.error).bold()
}

/// Warnings, such as a failed backup.
fn warning_style(theme: &Theme) -> Style {
    Style::new().fg(theme.warning())
}

/// The marker of a selected block that is not focused: the focus marker in the selection color,
/// dimmer (ui.md §2).
fn selection_style(theme: &Theme) -> Style {
    Style::new().fg(theme.selection).dim()
}

/// The band behind every line of the focused block, the full width of the pane (D-39), with the
/// text color that reads on it (D-125).
fn current_line_style(theme: &Theme) -> Style {
    Style::new().bg(theme.current_line).fg(theme.band_text)
}

#[cfg(test)]
mod tests {
    use std::sync::LazyLock;

    use ratatui::style::Color;

    use super::*;
    use crate::ui::keymap::Keymap;
    use crate::{
        app::{Animations, Menu, Message, SelectionChange, State},
        document::format,
        ui::theme::{ColorSupport, ThemeChoice},
    };

    /// The theme the widgets are drawn in: Terminal Dark, the default theme.
    pub(super) static THEME: LazyLock<Theme> =
        LazyLock::new(|| ThemeChoice::DEFAULT.colors(ColorSupport::Ansi, None));

    const TODAY: Date = jiff::civil::date(2026, 10, 5);

    /// The icons the tests draw: the Unicode markers of ui.md §2.
    const ICONS: IconSet = IconSet::Unicode;

    /// A view of `rows` on [`TODAY`] drawing [`ICONS`].
    fn outline(rows: &[Row]) -> OutlineView<'_> {
        OutlineView::new(rows, TODAY, &THEME).icons(ICONS)
    }

    /// Draws `rows` with nothing focused and returns the `width` × `height` columns right of
    /// the gutter.
    fn draw(rows: &[Row], width: u16, height: u16) -> Buffer {
        draw_view(outline(rows), width, height)
    }

    /// Draws `view` and returns the `width` × `height` columns right of the gutter.
    fn draw_view(view: OutlineView, width: u16, height: u16) -> Buffer {
        let mut buf = Buffer::empty(Rect::new(0, 0, width + GUTTER_WIDTH, height));
        view.render(buf.area, &mut buf);
        let mut text = Buffer::empty(Rect::new(0, 0, width, height));
        for y in 0..height {
            for x in 0..width {
                text[(x, y)] = buf[(x + GUTTER_WIDTH, y)].clone();
            }
        }
        text
    }

    /// A date chip as drawn: its icon, then the date in words.
    fn chip(icon: Icon, date: &str) -> String {
        format!("{} {date}", icon.glyph(ICONS))
    }

    /// `text`, then `chips` ending at column `width`; every character is one cell wide.
    fn at_right(text: &str, chips: &str, width: usize) -> String {
        format!("{text}{chips:>pad$}", pad = width - text.chars().count())
    }

    #[track_caller]
    fn render(text: &str, width: u16, height: u16) -> Buffer {
        draw(
            &State::new(format::parse(text), None).rows().to_vec(),
            width,
            height,
        )
    }

    #[track_caller]
    fn render_scrolled(offset: usize, focused: Option<usize>, area: Rect) -> Buffer {
        let rows = State::new(format::parse("- a\n- b\n- c\n- d"), None)
            .rows()
            .to_vec();
        let mut buf = Buffer::empty(area);
        outline(&rows)
            .offset(offset)
            .focused(focused)
            .render(area, &mut buf);
        buf
    }

    #[test]
    fn draws_markers_indents_projects_and_dim_text() {
        let mut expected = Buffer::with_lines([
            "Home:        ",
            "  - Milk     ",
            "    on sale  ",
            "note         ",
        ]);
        expected.set_style(Rect::new(0, 0, 5, 1), Style::new().bold().fg(THEME.primary));
        expected.set_style(Rect::new(4, 2, 7, 1), Style::new().fg(THEME.dim_text));
        expected.set_style(Rect::new(0, 3, 4, 1), Style::new().fg(THEME.dim_text));
        assert_eq!(
            render("Home:\n\t- Milk\n\t\ton sale\nnote", 13, 4),
            expected
        );
    }

    // FR-DONE-01, D-40
    #[test]
    fn done_blocks_are_dimmed_and_struck_through_and_done_tasks_checked() {
        let mut expected = Buffer::with_lines(["✔ a ", "- b ", "P:  ", "n   "]);
        expected.set_style(Rect::new(0, 0, 2, 1), Style::new().dim());
        expected.set_style(Rect::new(2, 0, 1, 1), Style::new().dim().crossed_out());
        let struck = |style: Style| style.dim().crossed_out();
        expected.set_style(
            Rect::new(0, 2, 2, 1),
            struck(Style::new().bold().fg(THEME.primary)),
        );
        expected.set_style(
            Rect::new(0, 3, 1, 1),
            struck(Style::new().fg(THEME.dim_text)),
        );
        assert_eq!(
            render("- a @done\n- b\nP: @done\nn @done(2026-10-01)", 4, 4),
            expected
        );
        let mut expected = Buffer::with_lines(["S     ", "u     ", "──────", "f()   "]);
        expected.set_style(
            Rect::new(0, 0, 1, 1),
            struck(Style::new().bold().italic().fg(THEME.headers)),
        );
        expected.set_style(
            Rect::new(0, 1, 1, 1),
            struck(Style::new().underlined().cyan()),
        );
        expected.set_style(Rect::new(0, 2, 6, 1), divider_style(&THEME));
        expected.set_style(
            Rect::new(0, 3, 3, 1),
            struck(Style::new().fg(THEME.dim_text)),
        );
        assert_eq!(
            render(
                "S @section @done\nu @url(x) @done\n--- @done\nf() @code @done",
                6,
                4
            ),
            expected
        );
    }

    // FR-DONE-01, D-40
    #[test]
    fn every_block_inside_a_done_block_is_dimmed_but_not_struck_through() {
        let text = "P: @done\n\t- a\n\t\tn\n\tS @section\n\tu @url(x)\n\t---\n\tf() @code\n- b";
        let mut expected = Buffer::with_lines([
            "P:      ",
            "  - a   ",
            "    n   ",
            "  S     ",
            "  u     ",
            "  ──────",
            "  f()   ",
            "- b     ",
        ]);
        let dim = Style::new().dim();
        expected.set_style(
            Rect::new(0, 0, 2, 1),
            Style::new().bold().fg(THEME.primary).dim().crossed_out(),
        );
        expected.set_style(Rect::new(2, 1, 3, 1), dim);
        expected.set_style(Rect::new(4, 2, 1, 1), Style::new().fg(THEME.dim_text).dim());
        expected.set_style(
            Rect::new(2, 3, 1, 1),
            Style::new().bold().italic().fg(THEME.headers).dim(),
        );
        expected.set_style(
            Rect::new(2, 4, 1, 1),
            Style::new().dim().underlined().cyan(),
        );
        expected.set_style(Rect::new(2, 5, 6, 1), divider_style(&THEME));
        expected.set_style(Rect::new(2, 6, 3, 1), Style::new().fg(THEME.dim_text).dim());
        assert_eq!(render(text, 8, 8), expected);
    }

    /// The date prompt showing `text`, selected, with `date` as what it resolves to, drawn over
    /// 30 × 4 cells.
    fn date_prompt(text: &str, date: Result<Option<Date>, DateError>) -> Buffer {
        let view = DatePromptView {
            tag: DateTag::Start,
            text,
            caret: text.len(),
            selection: Some(0..text.len()),
            date,
        };
        let panel = DatePromptPanel::new(&view, &THEME);
        let area = Rect::new(0, 0, 30, DatePromptPanel::HEIGHT);
        let mut buf = Buffer::empty(area);
        assert_eq!(panel.caret(area), ((2 + text_width(text), 1), 0));
        panel.render(area, &mut buf);
        buf
    }

    fn text_width(text: &str) -> u16 {
        u16::try_from(text.len()).unwrap()
    }

    // FR-TAG-03, ui.md §1, D-54: its border and title in the accent color.
    #[test]
    fn the_date_prompt_shows_the_text_selected_and_the_date_it_resolves_to() {
        let mut expected = Buffer::with_lines([
            "┌ Start date ────────────────┐",
            "│ fri                        │",
            "│ Fri 9 Oct 2026             │",
            "└────────────────────────────┘",
        ]);
        let accent = Style::new().fg(THEME.accent);
        expected.set_style(Rect::new(0, 0, 30, 1), accent);
        expected.set_style(Rect::new(0, 3, 30, 1), accent);
        expected.set_style(Rect::new(0, 1, 1, 2), accent);
        expected.set_style(Rect::new(29, 1, 1, 2), accent);
        expected.set_style(Rect::new(2, 1, 3, 1), Style::new().reversed());
        assert_eq!(
            date_prompt("fri", Ok(Some(jiff::civil::date(2026, 10, 9)))),
            expected
        );
    }

    // FR-TAG-03, search.md §4
    #[test]
    fn the_date_prompt_says_why_a_text_is_no_date() {
        let preview = |text: &str, date| {
            let buf = date_prompt(text, date);
            (0..30)
                .map(|x| buf[(x, 2)].symbol().to_owned())
                .collect::<String>()
        };
        assert_eq!(
            preview("", Err(DateError::Empty)),
            "│ No date: Enter removes it  │",
            "a blank text removes the date"
        );
        assert_eq!(
            preview("9999-12-31 +1d", Err(DateError::OutOfRange { offset: 11 })),
            "│ Out of range               │"
        );
        assert_eq!(
            preview("next xyz", Err(DateError::Unexpected { offset: 5 })),
            "│ Not a date from “xyz”      │"
        );
    }

    /// The command menu of a session on `- a` after `keys`, drawn at its size but at most
    /// `height` rows tall.
    fn command_menu(keys: &[crate::app::MenuInput], height: u16) -> Buffer {
        let mut state = State::new(format::parse("- a"), None);
        state.update(Message::EditAtEnd);
        state.update(Message::OpenCommandMenu {
            today: jiff::civil::date(2026, 10, 6),
        });
        for key in keys {
            state.update(Message::Menu(Menu::CommandMenu, *key));
        }
        let menu = state.command_menu().unwrap();
        let popup = Popup::commands(&menu, ICONS, &THEME);
        let (width, full) = popup.size();
        let mut buf = Buffer::empty(Rect::new(0, 0, width, full.min(height)));
        popup.render(buf.area, &mut buf);
        buf
    }

    /// `expected` with the border and title of a `width` × `height` popup in the accent color.
    fn accent_frame(expected: &mut Buffer, width: u16, height: u16) {
        let accent = Style::new().fg(THEME.accent);
        expected.set_style(Rect::new(0, 0, width, 1), accent);
        expected.set_style(Rect::new(0, height - 1, width, 1), accent);
        expected.set_style(Rect::new(0, 1, 1, height - 2), accent);
        expected.set_style(Rect::new(width - 1, 1, 1, height - 2), accent);
    }

    // D-50, D-54, ui.md §5
    #[test]
    fn the_command_menu_shows_the_matches_under_its_title_and_the_filter_at_the_bottom() {
        use crate::app::MenuInput::{Next, Type};
        let due = Icon::Due.glyph(ICONS);
        let mut expected = Buffer::with_lines([
            "┌Commands:─────────┐".to_owned(),
            format!("│  {due} Set Due Date  │"),
            format!("│  {due} Due Today     │"),
            format!("│  {due} Due Tomorrow  │"),
            "└/due──────────────┘".to_owned(),
        ]);
        accent_frame(&mut expected, 20, 5);
        expected.set_style(Rect::new(1, 2, 18, 1), Style::new().reversed());
        for y in 1..4 {
            expected.set_style(Rect::new(3, y, 1, 1), due_style(&THEME));
        }
        assert_eq!(
            command_menu(&[Type('d'), Type('u'), Type('e'), Next], 20),
            expected
        );
    }

    // FR-KEY-06, ui.md §5
    #[test]
    fn the_context_menu_shows_each_commands_keys_right_aligned_and_its_filter_as_typed() {
        let mut state = State::new(format::parse("- a"), None);
        state.update(Message::OpenContextMenu);
        for c in "due t".chars() {
            state.update(Message::Menu(
                Menu::ContextMenu,
                crate::app::MenuInput::Type(c),
            ));
        }
        let keymap = Keymap::default();
        let popup = Popup::context_menu(
            &state.context_menu().unwrap(),
            |command| keymap.bindings(command, false),
            ICONS,
            &THEME,
        );
        assert_eq!(popup.size(), (23, 4));
        let mut buf = Buffer::empty(Rect::new(0, 0, 23, 4));
        popup.render(buf.area, &mut buf);
        let due = Icon::Due.glyph(ICONS);
        let mut expected = Buffer::with_lines([
            "┌Commands:────────────┐".to_owned(),
            format!("│  {due} Due Today     T  │"),
            format!("│  {due} Due Tomorrow  W  │"),
            "└due t────────────────┘".to_owned(),
        ]);
        accent_frame(&mut expected, 23, 4);
        expected.set_style(Rect::new(1, 1, 21, 1), Style::new().reversed());
        for y in 1..3 {
            expected.set_style(Rect::new(3, y, 1, 1), due_style(&THEME));
            expected.set_style(Rect::new(19, y, 1, 1), Style::new().fg(THEME.primary));
        }
        assert_eq!(buf, expected);
    }

    // D-50, D-54, ui.md §5
    #[test]
    fn a_command_menu_taller_than_its_room_scrolls_to_keep_the_highlight_in_view() {
        let [complete, star, flag, bookmark] =
            [Icon::Complete, Icon::Star, Icon::Flag, Icon::Bookmark].map(|icon| icon.glyph(ICONS));
        let mut expected = Buffer::with_lines([
            "┌Commands:─────────────┐".to_owned(),
            "│──────────────────────│".to_owned(),
            format!("│  {complete} Complete          │"),
            format!("│  {star} Toggle Star       │"),
            format!("│  {flag} Toggle Flag       │"),
            format!("│  {bookmark} Bookmark          │"),
            "└──────────────────────┘".to_owned(),
        ]);
        accent_frame(&mut expected, 24, 7);
        expected.set_style(Rect::new(1, 1, 22, 1), Style::new().dim());
        expected.set_style(Rect::new(1, 3, 22, 1), Style::new().reversed());
        expected.set_style(Rect::new(3, 3, 1, 1), today_style(&THEME));
        expected.set_style(Rect::new(3, 4, 1, 1), flag_style(&THEME));
        expected.set_style(Rect::new(3, 5, 1, 1), bookmark_style(&THEME));
        assert_eq!(
            command_menu(&[crate::app::MenuInput::Next; 4], 7),
            expected,
            "groups apart, the highlight on Toggle Star"
        );
    }

    // FR-ATT-02, ui.md §7
    #[test]
    fn open_attachments_has_the_note_icon() {
        assert_eq!(
            command_icon(Command::OpenAttachments, &THEME),
            (Icon::NoteAttachment, Style::new())
        );
    }

    // D-54: every entry has its icon, a color entry in its color.
    #[test]
    fn each_command_has_its_icon() {
        let cases = [
            (Command::Retype(Typed::Project), Icon::Project, Style::new()),
            (Command::Retype(Typed::Task), Icon::Task, Style::new()),
            (Command::Retype(Typed::Text), Icon::Note, Style::new()),
            (Command::Retype(Typed::Section), Icon::Section, Style::new()),
            (Command::ToggleDone, Icon::Complete, Style::new()),
            (
                Command::ToggleFlag(Flag::Star),
                Icon::Star,
                today_style(&THEME),
            ),
            (
                Command::ToggleFlag(Flag::Bookmark),
                Icon::Bookmark,
                bookmark_style(&THEME),
            ),
            (
                Command::ToggleFlag(Flag::Flagged),
                Icon::Flag,
                flag_style(&THEME),
            ),
            (
                Command::OpenDatePrompt(DateTag::Start),
                Icon::Start,
                start_style(&THEME),
            ),
            (
                Command::ChangeDate(DateTag::Due, crate::document::DateChange::Today),
                Icon::Due,
                due_style(&THEME),
            ),
            (
                Command::ClearDate(DateTag::Start),
                Icon::Start,
                start_style(&THEME),
            ),
            (
                Command::SetColor(Some(TagColor::Blue)),
                Icon::Color,
                Style::new().fg(Color::Blue),
            ),
            (Command::SetColor(None), Icon::Color, Style::new()),
            (
                Command::GoToView(SpecialView::Today),
                Icon::Today,
                today_style(&THEME),
            ),
            (
                Command::GoToView(SpecialView::Starred),
                Icon::Star,
                today_style(&THEME),
            ),
            (
                Command::GoToView(SpecialView::Flagged),
                Icon::Flag,
                flag_style(&THEME),
            ),
            (
                Command::Navigator(NavigatorInput::GoToInbox),
                Icon::Inbox,
                Style::new(),
            ),
            (Command::QuickAdd, Icon::QuickAdd, Style::new()),
            (Command::GoToProject, Icon::Project, Style::new()),
            (Command::OpenSettings, Icon::Settings, Style::new()),
            (
                Command::SetAnimations(Animations::Reduced),
                Icon::Animations,
                Style::new(),
            ),
            (Command::StartWeather, Icon::Weather, Style::new()),
            (Command::EditNode, Icon::Edit, Style::new()),
            (Command::QuickComment, Icon::Comments, Style::new()),
            (Command::OpenUrl, Icon::Link, Style::new()),
            (Command::Duplicate, Icon::Duplicate, Style::new()),
            (Command::Delete, Icon::Delete, Style::new()),
            (Command::Undo, Icon::Command, Style::new()),
        ];
        for (command, icon, style) in cases {
            assert_eq!(command_icon(command, &THEME), (icon, style), "{command:?}");
        }
    }

    // FR-BLK-08, keybindings.md §4
    #[test]
    fn the_type_picker_lists_the_types_and_the_section_entries_after_their_icons() {
        let mut state = State::new(format::parse("a"), None);
        state.update(Message::OpenTypePicker);
        let popup = Popup::block_types(&state.type_picker().unwrap(), ICONS);
        assert_eq!(popup.size(), (20, 7));
        let mut buf = Buffer::empty(Rect::new(0, 0, 20, 7));
        popup.render(buf.area, &mut buf);
        let mut expected = Buffer::with_lines([
            "┌Node type:────────┐",
            "│ ▸ Project        │",
            "│ ☐ Task           │",
            "│ ¶ Note           │",
            "│ § Make Section   │",
            "│ ¶ Remove Section │",
            "└──────────────────┘",
        ]);
        expected.set_style(Rect::new(1, 3, 18, 1), Style::new().reversed());
        assert_eq!(buf, expected);
        for c in "rem".chars() {
            state.update(Message::Menu(
                Menu::TypePicker,
                crate::app::MenuInput::Type(c),
            ));
        }
        let mut buf = Buffer::empty(Rect::new(0, 0, 20, 3));
        Popup::block_types(&state.type_picker().unwrap(), ICONS).render(buf.area, &mut buf);
        let mut expected = Buffer::with_lines([
            "┌Node type:────────┐",
            "│ ¶ Remove Section │",
            "└rem───────────────┘",
        ]);
        expected.set_style(Rect::new(1, 1, 18, 1), Style::new().reversed());
        assert_eq!(buf, expected);
    }

    // FR-TAG-05, keybindings.md §4, D-48
    #[test]
    fn the_color_picker_names_each_color_in_it_after_its_icon_and_number() {
        let mut state = State::new(format::parse("- a @blue"), None);
        state.update(Message::OpenColorPicker);
        let picker = state.color_picker().unwrap();
        let popup = Popup::colors(&picker, ICONS, &THEME);
        assert_eq!(popup.size(), (14, 7));
        let mut buf = Buffer::empty(Rect::new(0, 0, 14, 7));
        popup.render(buf.area, &mut buf);
        let mut expected = Buffer::with_lines([
            "┌Color:──────┐",
            "│ ● 1 Red    │",
            "│ ● 2 Yellow │",
            "│ ● 3 Green  │",
            "│ ● 4 Blue   │",
            "│ ●   None   │",
            "└────────────┘",
        ]);
        for (y, color) in [Color::Red, Color::Yellow, Color::Green, Color::Blue]
            .into_iter()
            .enumerate()
        {
            let y = u16::try_from(y).unwrap() + 1;
            expected.set_style(Rect::new(1, y, 12, 1), Style::new().fg(color));
        }
        expected.set_style(Rect::new(1, 4, 12, 1), Style::new().reversed());
        assert_eq!(buf, expected);
        state.update(Message::Menu(
            Menu::ColorPicker,
            crate::app::MenuInput::Type('w'),
        ));
        let picker = state.color_picker().unwrap();
        let mut buf = Buffer::empty(Rect::new(0, 0, 14, 3));
        Popup::colors(&picker, ICONS, &THEME).render(buf.area, &mut buf);
        let mut expected =
            Buffer::with_lines(["┌Color:──────┐", "│ ● 2 Yellow │", "└w───────────┘"]);
        expected.set_style(
            Rect::new(1, 1, 12, 1),
            Style::new().fg(Color::Yellow).reversed(),
        );
        assert_eq!(buf, expected);
    }

    // FR-TAG-05, D-48, D-138: `@orange` is no color and tints nothing
    #[test]
    fn a_color_tag_tints_the_background_of_any_block_after_its_indent() {
        let tint = |color| {
            Style::new()
                .bg(THEME.tint(color, false))
                .fg(THEME.band_text)
        };
        let mut expected = Buffer::with_lines(["- a   ", "P:    ", "  S   ", "n     ", "✔ d   "]);
        expected.set_style(Rect::new(0, 0, 6, 1), tint(TagColor::Red));
        expected.set_style(Rect::new(0, 1, 2, 1), Style::new().bold().fg(THEME.primary));
        expected.set_style(Rect::new(2, 2, 4, 1), tint(TagColor::Yellow));
        expected.set_style(
            Rect::new(2, 2, 1, 1),
            Style::new().bold().italic().fg(THEME.headers),
        );
        expected.set_style(Rect::new(0, 3, 6, 1), tint(TagColor::Green));
        expected.set_style(Rect::new(0, 3, 1, 1), Style::new().fg(THEME.dim_text));
        expected.set_style(Rect::new(0, 4, 6, 1), tint(TagColor::Blue));
        expected.set_style(Rect::new(0, 4, 2, 1), Style::new().dim());
        expected.set_style(Rect::new(2, 4, 1, 1), Style::new().dim().crossed_out());
        assert_eq!(
            render(
                "- a @red\nP: @orange\n\tS @section @yellow\nn @green\n- d @blue @done",
                6,
                5
            ),
            expected
        );
        let mut expected = Buffer::with_lines(["u     "]);
        expected.set_style(Rect::new(0, 0, 6, 1), tint(TagColor::Blue));
        expected.set_style(
            Rect::new(0, 0, 1, 1),
            Style::new().underlined().fg(THEME.link),
        );
        assert_eq!(
            render("u @url(x) @blue", 6, 1),
            expected,
            "a link keeps the link color"
        );
    }

    // D-39, D-48
    #[test]
    fn a_focused_colored_row_gets_a_brighter_tint_after_the_band() {
        // A truecolor theme, as the 16 colors have no brighter shade of a tint.
        let theme = ThemeChoice::named("nord")
            .unwrap()
            .colors(ColorSupport::TrueColor, None);
        let rows = State::new(format::parse("A:\n\t- a @green\n\t- b @green"), None)
            .rows()
            .to_vec();
        let mut buf = Buffer::empty(Rect::new(0, 0, 10, 3));
        OutlineView::new(&rows, TODAY, &theme)
            .icons(ICONS)
            .focused(Some(1))
            .render(Rect::new(0, 0, 8, 3), &mut buf);
        let band = theme.current_line;
        let bg = |x, y| buf[(x, y)].bg;
        assert_eq!(buf[(0, 1)].symbol(), FOCUS_MARKER);
        assert_eq!([bg(0, 1), bg(1, 1), bg(2, 1), bg(3, 1)], [band; 4]);
        assert_eq!(bg(4, 1), theme.tint(TagColor::Green, true));
        assert_eq!(bg(7, 1), theme.tint(TagColor::Green, true));
        assert_eq!(bg(4, 2), theme.tint(TagColor::Green, false));
        assert_eq!(bg(3, 2), Color::Reset, "no tint in the indent");
        assert_eq!(bg(8, 2), Color::Reset, "no tint past the pane");
        assert_ne!(
            theme.tint(TagColor::Green, true),
            theme.tint(TagColor::Green, false)
        );
    }

    // FR-TAG-04, D-47, ui.md §2
    #[test]
    fn star_and_bookmark_icons_follow_the_text() {
        let star = Icon::Star.glyph(ICONS);
        let bookmark = Icon::Bookmark.glyph(ICONS);
        let mut expected = Buffer::with_lines([
            at_right(&format!("- a {star}"), &chip(Icon::Due, "Fri"), 20),
            format!("{:<20}", format!("- b {star} {bookmark}")),
            format!("{:<20}", format!("P: {star}")),
            format!("{:<20}", format!("  - c {bookmark}")),
            format!(" {bookmark} {}", "─".repeat(17)),
        ]);
        expected.set_style(Rect::new(4, 0, 1, 1), today_style(&THEME));
        expected.set_style(Rect::new(15, 0, 5, 1), due_style(&THEME));
        expected.set_style(Rect::new(4, 1, 1, 1), today_style(&THEME));
        expected.set_style(Rect::new(6, 1, 1, 1), bookmark_style(&THEME));
        expected.set_style(
            Rect::new(0, 2, 2, 1),
            Style::new().bold().fg(THEME.primary).dim().crossed_out(),
        );
        expected.set_style(Rect::new(3, 2, 1, 1), today_style(&THEME).dim());
        expected.set_style(Rect::new(2, 3, 3, 1), Style::new().dim());
        expected.set_style(Rect::new(6, 3, 1, 1), bookmark_style(&THEME).dim());
        expected.set_style(Rect::new(1, 4, 1, 1), bookmark_style(&THEME));
        expected.set_style(Rect::new(3, 4, 17, 1), divider_style(&THEME));
        assert_eq!(
            render(
                "- a @due(2026-10-09) @star\n- b @bookmark @star(x)\nP: @star @done\n\t- c @bookmark\n--- @bookmark",
                20,
                5
            ),
            expected
        );
    }

    // FR-BLK-07, D-76
    #[test]
    fn a_titled_divider_shows_its_title_centered_in_its_rule_before_its_icons() {
        let bookmark = Icon::Bookmark.glyph(ICONS);
        let mut expected = Buffer::with_lines([
            "─── Plan ───".to_owned(),
            format!("  ─ Next {bookmark} ─"),
            "------      ".to_owned(),
        ]);
        expected.set_style(Rect::new(0, 0, 3, 1), divider_style(&THEME));
        expected.set_style(Rect::new(3, 0, 5, 1), Style::new().fg(THEME.dim_text));
        expected.set_style(Rect::new(9, 0, 3, 1), divider_style(&THEME));
        expected.set_style(Rect::new(2, 1, 1, 1), divider_style(&THEME));
        expected.set_style(Rect::new(3, 1, 5, 1), Style::new().fg(THEME.dim_text));
        expected.set_style(Rect::new(9, 1, 1, 1), bookmark_style(&THEME));
        expected.set_style(Rect::new(11, 1, 1, 1), divider_style(&THEME));
        expected.set_style(Rect::new(0, 2, 6, 1), Style::new().fg(THEME.dim_text));
        assert_eq!(
            render(
                "---Plan---
	--- Next --- @bookmark
------",
                12,
                3
            ),
            expected
        );
    }

    // FR-BLK-07, D-76
    #[test]
    fn a_tab_in_a_divider_title_is_drawn_as_a_space_and_counts_in_its_centering() {
        let buf = render("---a\tb---", 12, 1);
        let row: String = (0..12).map(|x| buf[(x, 0)].symbol()).collect();
        assert_eq!(row, "─── a b ────");
    }

    // D-91, ui.md §2
    #[test]
    fn a_flagged_block_shows_a_red_flag_before_its_other_icons() {
        let [flag, star, bookmark] =
            [Icon::Flag, Icon::Star, Icon::Bookmark].map(|icon| icon.glyph(ICONS));
        let mut state = State::new(
            format::parse(
                "- a @star @flag @bookmark\nP: @flag @done\n--- @flag\nQ: @flag(x)\n\t- d",
            ),
            None,
        );
        state.update(Message::CollapseAll);
        let rows = state.rows().to_vec();
        let mut expected = Buffer::with_lines([
            format!("{:<12}", format!("- a {flag} {star} {bookmark}")),
            format!("{:<12}", format!("P: {flag}")),
            format!(" {flag} {}", "─".repeat(9)),
            format!("{:<12}", format!("Q: {flag} ▸ 1")),
        ]);
        expected.set_style(Rect::new(4, 0, 1, 1), flag_style(&THEME));
        expected.set_style(Rect::new(6, 0, 1, 1), today_style(&THEME));
        expected.set_style(Rect::new(8, 0, 1, 1), bookmark_style(&THEME));
        expected.set_style(
            Rect::new(0, 1, 2, 1),
            Style::new().bold().fg(THEME.primary).dim().crossed_out(),
        );
        expected.set_style(Rect::new(3, 1, 1, 1), flag_style(&THEME).dim());
        expected.set_style(Rect::new(1, 2, 1, 1), flag_style(&THEME));
        expected.set_style(Rect::new(3, 2, 9, 1), divider_style(&THEME));
        expected.set_style(Rect::new(0, 3, 2, 1), Style::new().bold().fg(THEME.primary));
        expected.set_style(Rect::new(3, 3, 1, 1), flag_style(&THEME));
        expected.set_style(Rect::new(4, 3, 4, 1), Style::new().dim());
        let view = outline(&rows);
        assert_eq!(draw_view(view, 12, 4), expected);
        assert_eq!(
            view.hit(14, 3, 7),
            Some((3, true)),
            "the `▸` after the flag"
        );
        assert_eq!(view.hit(14, 3, 5), Some((3, false)), "the flag");
    }

    // FR-ATT-02, FR-ATT-06, attachments.md §2, D-154
    #[test]
    fn attachment_icons_show_in_the_headers_color_at_the_right_before_the_date_chips() {
        let [note, comments, flag] =
            [Icon::NoteAttachment, Icon::Comments, Icon::Flag].map(|icon| icon.glyph(ICONS));
        let text = "- a @flag @due(2026-10-09)\n\tNOTE @hidden\n\t\tn\n\tCOMMENTS @hidden\n\t\tx\n\t\ty\n- b @done\n\tCOMMENTS @hidden\n\t\tz";
        let mut state = State::new(format::parse(text), None);
        let rows = state.rows().to_vec();
        let mut expected = Buffer::with_lines([
            at_right(
                &format!("- a {flag}"),
                &format!("{note} {comments} 2 {}", chip(Icon::Due, "Fri")),
                24,
            ),
            at_right("✔ b", &format!("{comments} 1"), 24),
        ]);
        expected.set_style(Rect::new(4, 0, 1, 1), flag_style(&THEME));
        let icon = Style::new().fg(THEME.headers);
        expected.set_style(Rect::new(13, 0, 1, 1), icon);
        expected.set_style(Rect::new(15, 0, 3, 1), icon);
        expected.set_style(Rect::new(19, 0, 5, 1), due_style(&THEME));
        expected.set_style(Rect::new(0, 1, 2, 1), Style::new().dim());
        expected.set_style(Rect::new(2, 1, 1, 1), Style::new().dim().crossed_out());
        expected.set_style(Rect::new(21, 1, 3, 1), icon.dim());
        assert_eq!(draw(&rows, 24, 2), expected);
        for kind in Attachment::ALL {
            state.update(Message::Configure(crate::app::Configuration::Attachments(
                kind, false,
            )));
        }
        assert!(
            state
                .rows()
                .iter()
                .all(|row| !row.note && row.comments == 0),
            "attachments are off"
        );
    }

    // D-47, ui.md §2
    #[test]
    fn a_collapsed_blocks_count_follows_its_icons() {
        let mut state = State::new(format::parse("Q: @bookmark\n\t- d"), None);
        state.update(Message::CollapseAll);
        let mut expected =
            Buffer::with_lines([format!("Q: {} ▸ 1  ", Icon::Bookmark.glyph(ICONS))]);
        expected.set_style(Rect::new(0, 0, 2, 1), Style::new().bold().fg(THEME.primary));
        expected.set_style(Rect::new(3, 0, 1, 1), bookmark_style(&THEME));
        expected.set_style(Rect::new(4, 0, 4, 1), Style::new().dim());
        assert_eq!(draw(&state.rows().to_vec(), 10, 1), expected);
    }

    // D-67, FR-KEY-05
    #[test]
    fn a_fold_hiding_no_open_task_shows_its_marker_alone() {
        let mut state = State::new(format::parse("P:\n\tn\n---\n\t- z @done"), None);
        state.update(Message::CollapseAll);
        let rows = state.rows().to_vec();
        let mut expected = Buffer::with_lines(["P: ▸   ", " ▸ ────"]);
        expected.set_style(Rect::new(0, 0, 2, 1), Style::new().bold().fg(THEME.primary));
        expected.set_style(Rect::new(2, 0, 2, 1), Style::new().dim());
        expected.set_style(Rect::new(0, 1, 2, 1), Style::new().dim());
        expected.set_style(Rect::new(3, 1, 4, 1), divider_style(&THEME));
        assert_eq!(draw(&rows, 7, 2), expected);
        let view = outline(&rows);
        assert_eq!(view.hit(9, 0, 5), Some((0, true)), "the `▸`");
        assert_eq!(view.hit(9, 0, 6), Some((0, false)), "after it");
        assert_eq!(view.hit(9, 1, 3), Some((1, true)), "before the rule");
    }

    // FR-NAV-02
    #[test]
    fn collapsed_blocks_show_a_dim_count_after_their_text() {
        let text = "P:\n\t- t\nn\nm\n\t- x\nS @section\n\t- y\n---\n\t- z\nf() @code\n\t- w\n- v";
        let mut state = State::new(format::parse(text), None);
        state.update(Message::CollapseAll);
        let buf = draw(&state.rows().to_vec(), 14, 8);
        let mut expected = Buffer::with_lines([
            "P: ▸ 1        ",
            "n             ",
            "m ▸ 1         ",
            "S ▸ 1         ",
            " ▸ 1 ─────────",
            "f() ▸ 1       ",
            "- v           ",
            "              ",
        ]);
        let dim = Style::new().dim();
        expected.set_style(Rect::new(0, 0, 2, 1), Style::new().bold().fg(THEME.primary));
        expected.set_style(Rect::new(2, 0, 4, 1), dim);
        expected.set_style(Rect::new(0, 1, 1, 2), Style::new().fg(THEME.dim_text));
        expected.set_style(Rect::new(1, 2, 4, 1), dim);
        expected.set_style(
            Rect::new(0, 3, 1, 1),
            Style::new().bold().italic().fg(THEME.headers),
        );
        expected.set_style(Rect::new(1, 3, 4, 1), dim);
        expected.set_style(Rect::new(0, 4, 4, 1), dim);
        expected.set_style(Rect::new(5, 4, 9, 1), divider_style(&THEME));
        expected.set_style(Rect::new(0, 5, 3, 1), Style::new().fg(THEME.dim_text));
        expected.set_style(Rect::new(3, 5, 4, 1), dim);
        assert_eq!(buf, expected);
    }

    // FR-FMT-01, D-45, D-49
    #[test]
    fn inline_formatting_is_drawn_over_the_block_style_with_its_delimiters_hidden() {
        let mut expected = Buffer::with_lines([
            "- a b c https://x.y ",
            "P q:                ",
            "✔ d                 ",
            "n `                 ",
        ]);
        expected.set_style(Rect::new(2, 0, 1, 1), Style::new().bold());
        expected.set_style(Rect::new(4, 0, 1, 1), Style::new().dim());
        expected.set_style(
            Rect::new(8, 0, 11, 1),
            Style::new().underlined().fg(THEME.link),
        );
        let project = Style::new().bold().fg(THEME.primary);
        expected.set_style(Rect::new(0, 1, 4, 1), project);
        expected.set_style(Rect::new(2, 1, 1, 1), project.dim());
        expected.set_style(Rect::new(0, 2, 2, 1), Style::new().dim());
        expected.set_style(
            Rect::new(2, 2, 1, 1),
            Style::new().dim().crossed_out().bold(),
        );
        expected.set_style(Rect::new(0, 3, 3, 1), Style::new().fg(THEME.dim_text));
        assert_eq!(
            render(
                "- **a** `b` c https://x.y\nP `q`:\n- **d** @done\nn `",
                20,
                4
            ),
            expected
        );
    }

    // FR-FMT-03, D-45, D-49
    #[test]
    fn text_blocks_draw_headings_and_links_with_their_markers_hidden() {
        let mut expected = Buffer::with_lines([
            "A           ",
            "B           ",
            "C d         ",
            "e f https:/…",
            "H mailto:g  ",
            "- # i       ",
        ]);
        let text = Style::new().fg(THEME.dim_text);
        expected.set_style(Rect::new(0, 0, 1, 1), text.bold().underlined());
        expected.set_style(Rect::new(0, 1, 1, 1), text.bold());
        expected.set_style(Rect::new(0, 2, 3, 1), text.bold());
        expected.set_style(Rect::new(2, 2, 1, 1), Style::new().dim());
        let link = text.underlined().fg(THEME.link);
        expected.set_style(Rect::new(0, 3, 4, 1), text);
        expected.set_style(Rect::new(0, 3, 1, 1), link);
        expected.set_style(Rect::new(4, 3, 8, 1), link);
        expected.set_style(
            Rect::new(0, 4, 12, 1),
            Style::new()
                .bg(THEME.tint(TagColor::Red, false))
                .fg(THEME.band_text),
        );
        expected.set_style(Rect::new(0, 4, 10, 1), text.bold().underlined());
        expected.set_style(
            Rect::new(2, 4, 8, 1),
            Style::new().fg(THEME.link).underlined(),
        );
        expected.set_style(
            Rect::new(4, 5, 1, 1),
            Style::new().fg(THEME.link).underlined(),
        );
        assert_eq!(
            render(
                "# A\n## B\n### C `d`\n[e](f) f <https://g.h>\n# H <mailto:g> @red\n- # [i](j)",
                12,
                6
            ),
            expected
        );
    }

    // FR-BLK-06, FR-FMT-03, D-45
    #[test]
    fn every_block_draws_its_links_and_a_line_with_a_url_as_a_link() {
        let mut expected = Buffer::with_lines([
            "P a:        ",
            "S https://b ",
            "- c d       ",
            "- e         ",
            "f           ",
        ]);
        let link = Style::new().underlined().fg(THEME.link);
        let project = Style::new().bold().fg(THEME.primary);
        expected.set_style(Rect::new(0, 0, 4, 1), project);
        expected.set_style(Rect::new(2, 0, 1, 1), project.patch(link));
        let section = Style::new().bold().italic().fg(THEME.headers);
        expected.set_style(Rect::new(0, 1, 11, 1), section);
        expected.set_style(Rect::new(2, 1, 9, 1), section.patch(link));
        expected.set_style(Rect::new(4, 2, 1, 1), link);
        expected.set_style(Rect::new(2, 3, 1, 1), link);
        expected.set_style(
            Rect::new(0, 4, 1, 1),
            Style::new().fg(THEME.dim_text).patch(link),
        );
        assert_eq!(
            render(
                "P [a](https://x.y):\nS <https://b> @section\n- c [d](u)\n- e @url(https://x.y)\nf @url",
                12,
                5
            ),
            expected
        );
    }

    // D-7, D-142, navigation §7
    #[test]
    fn the_today_header_names_the_view_after_its_icon_in_bold_then_the_date_plain() {
        let header = view_header(
            SpecialView::Today,
            jiff::civil::date(2026, 10, 18),
            ICONS,
            &THEME,
        );
        assert_eq!(
            header.to_string(),
            format!("{} Today, Oct 18, 2026", Icon::Today.glyph(ICONS))
        );
        assert_eq!(header.spans[0].style, today_style(&THEME).bold());
        assert_eq!(header.spans[1].style, Style::new().bold());
        assert_eq!(header.spans[2].style, Style::new());
        assert_eq!(header.style, Style::new());
    }

    // D-142: a single-digit day has no leading zero.
    #[test]
    fn the_today_header_writes_the_day_without_a_leading_zero() {
        let header = view_header(
            SpecialView::Today,
            jiff::civil::date(2027, 1, 3),
            ICONS,
            &THEME,
        );
        assert!(header.to_string().ends_with(" Today, Jan 3, 2027"));
    }

    // D-92: Starred's icon is the star that marks a starred block.
    #[test]
    fn the_starred_header_names_the_view_after_the_star() {
        let header = view_header(SpecialView::Starred, TODAY, ICONS, &THEME);
        assert_eq!(
            header.to_string(),
            format!("{} Starred", Icon::Star.glyph(ICONS))
        );
        assert_eq!(header.spans[0].style, today_style(&THEME).bold());
        assert_eq!(header.spans[1].style, Style::new().bold());
    }

    // FR-TAG-14, D-93
    #[test]
    fn the_flagged_header_names_the_view_after_a_red_flag() {
        let header = view_header(SpecialView::Flagged, TODAY, ICONS, &THEME);
        assert_eq!(
            header.to_string(),
            format!("{} Flagged", Icon::Flag.glyph(ICONS))
        );
        assert_eq!(header.spans[0].style, flag_style(&THEME).bold());
    }

    // D-7, ui.md §2
    #[test]
    fn a_today_entry_shows_its_path_dimmed_after_its_icons_and_before_its_chips() {
        let mut state = State::new(
            format::parse("A:\n\tB:\n\t\t- c @star @due(2026-10-05)\n"),
            None,
        );
        state.update(Message::Tick {
            now: std::time::Duration::ZERO,
            today: TODAY,
        });
        state.update(Message::ToggleNavigator);
        state.update(Message::Navigator(crate::app::NavigatorInput::Choose));
        let star = Icon::Star.glyph(ICONS);
        let mut expected = Buffer::with_lines([at_right(
            &format!("- c {star}  A › B"),
            &chip(Icon::Due, "today"),
            24,
        )]);
        expected.set_style(Rect::new(4, 0, 1, 1), today_style(&THEME));
        expected.set_style(Rect::new(5, 0, 7, 1), Style::new().dim());
        expected.set_style(Rect::new(17, 0, 7, 1), due_style(&THEME));
        assert_eq!(draw(&state.rows().to_vec(), 24, 1), expected);
    }

    // FR-NAV-03
    #[test]
    fn breadcrumbs_start_at_home_and_drop_crumbs_from_the_left_to_fit() {
        let crumbs = ["Work".to_owned(), "Report".to_owned(), "Draft".to_owned()];
        let text = |width| breadcrumbs(&crumbs, width, ICONS).to_string();
        assert_eq!(breadcrumbs(&[], 0, ICONS).to_string(), "⌂");
        assert_eq!(text(25), "⌂ › Work › Report › Draft");
        assert_eq!(text(24), "… › Report › Draft");
        assert_eq!(text(17), "… › Draft");
        assert_eq!(text(3), "… › Draft", "the last crumb always stays");
        assert_eq!(breadcrumbs(&crumbs, 25, ICONS).style, Style::new().bold());
    }

    // FR-KEY-05
    #[test]
    fn a_column_of_the_breadcrumbs_names_the_crumb_drawn_there() {
        let crumbs = ["Work".to_owned(), "日本".to_owned(), "Draft".to_owned()];
        let at = |width, column| crumb_at(&crumbs, width, ICONS, column);
        // ⌂ › Work › 日本 › Draft
        assert_eq!(at(30, 0), Some(0));
        assert_eq!(at(30, 1), None, "a separator");
        assert_eq!(at(30, 4), Some(1));
        assert_eq!(at(30, 7), Some(1));
        assert_eq!(at(30, 8), None);
        assert_eq!(at(30, 11), Some(2));
        assert_eq!(at(30, 14), Some(2), "日本 is 4 columns wide");
        assert_eq!(at(30, 15), None);
        assert_eq!(at(30, 18), Some(3));
        assert_eq!(at(30, 23), None, "past the end");
        // … › 日本 › Draft
        assert_eq!(at(20, 0), None, "the … stands for no one crumb");
        assert_eq!(at(20, 3), None, "a separator after the …");
        assert_eq!(at(20, 4), Some(2));
        assert_eq!(at(20, 11), Some(3));
        // … › Draft, cut at the edge
        assert_eq!(at(6, 4), Some(3));
        assert_eq!(at(6, 6), None, "not drawn");
        assert_eq!(crumb_at(&[], 1, ICONS, 0), Some(0));
    }

    // FR-NAV-03, FR-KEY-05
    #[test]
    fn a_tab_in_a_crumb_is_drawn_as_a_space_that_fits_and_clicks_as_one_column() {
        let crumbs = ["Big\tWork".to_owned(), "Draft".to_owned()];
        assert_eq!(
            breadcrumbs(&crumbs, 20, ICONS).to_string(),
            "⌂ › Big Work › Draft"
        );
        assert_eq!(
            breadcrumbs(&crumbs, 19, ICONS).to_string(),
            "… › Draft",
            "the tab takes a column"
        );
        assert_eq!(crumb_at(&crumbs, 20, ICONS, 11), Some(1));
        assert_eq!(crumb_at(&crumbs, 20, ICONS, 12), None, "a separator");
    }

    // FR-NAV-03
    #[test]
    fn the_title_row_is_styled_by_its_type_in_bold_over_its_indented_children() {
        let title = |text: &str| {
            let mut state = State::new(format::parse(text), None);
            state.update(Message::FocusNext);
            state.update(Message::ZoomIn);
            draw(&state.rows().to_vec(), 6, 3)
        };
        let mut expected = Buffer::with_lines(["m     ", "  - t ", "      "]);
        expected.set_style(
            Rect::new(0, 0, 1, 1),
            Style::new().bold().fg(THEME.dim_text),
        );
        assert_eq!(title("P:\n\tm\n\t\t- t"), expected, "text is dim");
        let mut expected = Buffer::with_lines(["Q:    ", "  - t ", "      "]);
        expected.set_style(Rect::new(0, 0, 2, 1), Style::new().bold().fg(THEME.primary));
        assert_eq!(title("P:\n\tQ:\n\t\t- t"), expected, "a project is colored");
        let mut expected = Buffer::with_lines(["- t   ", "  - u ", "      "]);
        expected.set_style(Rect::new(2, 0, 1, 1), Style::new().bold());
        assert_eq!(
            title("P:\n\t- t\n\t\t- u"),
            expected,
            "a task has its marker"
        );
    }

    /// The first row of `text` drawn as `editor` edits it, `width` columns wide, with the caret's
    /// column.
    fn edited(text: &str, editor: &Editor, width: u16) -> (Buffer, usize) {
        let (buf, caret) = edited_from(text, editor, 0, width);
        (buf, caret.column)
    }

    /// The first row of `text` drawn as `editor` edits it, `width` columns wide, its text scrolled
    /// on from `scroll` columns, with where the caret is.
    fn edited_from(text: &str, editor: &Editor, scroll: usize, width: u16) -> (Buffer, Caret) {
        let rows = State::new(format::parse(text), None).rows().to_vec();
        let mut buf = Buffer::empty(Rect::new(0, 0, width, 1));
        let (line, caret) =
            editor_line(&rows[0], editor, scroll, usize::from(width), ICONS, &THEME);
        line.render(buf.area, &mut buf);
        (buf, caret)
    }

    fn editor(text: &str, caret: usize, selection: Option<Range<usize>>) -> Editor<'_> {
        Editor {
            id: crate::document::ItemId::default(),
            text,
            caret,
            selection,
        }
    }

    // FR-MODE-02
    #[test]
    fn the_editor_draws_the_text_as_typed_after_the_marker_with_the_selection_reversed() {
        let (buf, caret) = edited("- a", &editor("ab:cd", 3, Some(1..3)), 9);
        let mut expected = Buffer::with_lines(["- ab:cd  "]);
        expected.set_style(Rect::new(3, 0, 2, 1), Style::new().reversed());
        assert_eq!(buf, expected);
        assert_eq!(caret, 5, "after the marker and the text before the caret");
    }

    // FR-MODE-02
    #[test]
    fn a_tab_in_the_text_is_drawn_as_a_space_in_the_outline_and_the_editor() {
        assert_eq!(render("- a\tb", 6, 1), Buffer::with_lines(["- a b "]));
        let (buf, caret) = edited("- a", &editor("a\tb\tc", 4, Some(1..2)), 8);
        let mut expected = Buffer::with_lines(["- a b c "]);
        expected.set_style(Rect::new(3, 0, 1, 1), Style::new().reversed());
        assert_eq!(buf, expected);
        assert_eq!(caret, 6, "the tab takes the column it is drawn in");
    }

    // D-7, ui.md §2
    #[test]
    fn a_tab_in_a_today_entrys_path_is_drawn_as_a_space() {
        let mut state = State::new(format::parse("Big\tWork:\n\t- c @due(2026-10-05)\n"), None);
        state.update(Message::Tick {
            now: std::time::Duration::ZERO,
            today: TODAY,
        });
        state.update(Message::ToggleNavigator);
        state.update(Message::Navigator(crate::app::NavigatorInput::Choose));
        let line = draw(&state.rows().to_vec(), 24, 1);
        assert_eq!(
            (0..12).map(|x| line[(x, 0)].symbol()).collect::<String>(),
            "- c  Big Wor"
        );
    }

    // FR-BLK-07, D-52
    #[test]
    fn the_editor_shows_a_dividers_dashes_as_text() {
        let (buf, _) = edited("--- @x", &editor("---", 3, None), 5);
        let mut expected = Buffer::with_lines(["---  "]);
        expected.set_style(Rect::new(0, 0, 3, 1), Style::new().fg(THEME.dim_text));
        assert_eq!(buf, expected);
    }

    // FR-MODE-02
    #[test]
    fn the_editor_shows_a_projects_colon_as_text_styled_as_the_project() {
        let (buf, caret) = edited("Inbox:", &editor("Inbox:", 5, None), 8);
        let mut expected = Buffer::with_lines(["Inbox:  "]);
        expected.set_style(Rect::new(0, 0, 6, 1), Style::new().bold().fg(THEME.primary));
        assert_eq!(buf, expected);
        assert_eq!(caret, 5);
    }

    // FR-MODE-02
    #[test]
    fn the_editor_scrolls_the_text_by_graphemes_to_keep_the_caret_in_view() {
        let (buf, caret) = edited("- a", &editor("日本語ab", 11, None), 6);
        assert_eq!(buf, Buffer::with_lines(["- ab  "]));
        assert_eq!(caret, 4);
        let (buf, caret) = edited("- a", &editor("日本語ab", 6, Some(0..9)), 6);
        let mut expected = Buffer::with_lines(["- 本語"]);
        for x in [2, 4] {
            expected.set_style(Rect::new(x, 0, 1, 1), Style::new().reversed());
        }
        assert_eq!(
            buf, expected,
            "the scrolled-off part of the selection is not drawn"
        );
        assert_eq!(caret, 4);
        let (buf, caret) = edited("- a", &editor("abc", 0, None), 3);
        assert_eq!(
            buf,
            Buffer::with_lines(["- a"]),
            "no scrolling while the caret fits"
        );
        assert_eq!(caret, 2);
    }

    // FR-MODE-02
    #[test]
    fn the_editor_scrolls_the_text_only_as_far_as_keeps_the_caret_in_view() {
        // `abcdefghij` in 8 columns after `- `: at the end it is scrolled 5 columns.
        let text = "abcdefghij";
        let (buf, caret) = edited_from("- a", &editor(text, 10, None), 0, 8);
        assert_eq!(buf, Buffer::with_lines(["- fghij "]));
        assert_eq!(
            caret,
            Caret {
                column: 7,
                scroll: 5
            }
        );
        let (buf, caret) = edited_from("- a", &editor(text, 8, None), 5, 8);
        assert_eq!(
            buf,
            Buffer::with_lines(["- fghij "]),
            "the caret moves left in view, the text stays"
        );
        assert_eq!(
            caret,
            Caret {
                column: 5,
                scroll: 5
            }
        );
        let (buf, caret) = edited_from("- a", &editor(text, 5, None), 5, 8);
        assert_eq!(buf, Buffer::with_lines(["- fghij "]));
        assert_eq!(caret.column, 2, "at the left edge");
        let (buf, caret) = edited_from("- a", &editor(text, 4, None), 5, 8);
        assert_eq!(
            buf,
            Buffer::with_lines(["- efghij"]),
            "past the left edge the text scrolls to the caret"
        );
        assert_eq!(
            caret,
            Caret {
                column: 2,
                scroll: 4
            }
        );
        let (buf, caret) = edited_from("- a", &editor(text, 8, None), 1, 8);
        assert_eq!(
            buf,
            Buffer::with_lines(["- defghi"]),
            "past the right edge it scrolls as little as shows the caret"
        );
        assert_eq!(
            caret,
            Caret {
                column: 7,
                scroll: 3
            }
        );
        let (buf, caret) = edited_from("- a", &editor("abcdefg", 7, None), 5, 8);
        assert_eq!(
            buf,
            Buffer::with_lines(["- cdefg "]),
            "no further than shows the end of the text"
        );
        assert_eq!(
            caret,
            Caret {
                column: 7,
                scroll: 2
            }
        );
        let (_, caret) = edited_from("- a", &editor("日本語ab", 6, None), 1, 6);
        assert_eq!(
            caret,
            Caret {
                column: 4,
                scroll: 2
            },
            "by whole graphemes, as the same scroll draws it again"
        );
        let (_, again) = edited_from("- a", &editor("日本語ab", 6, None), 2, 6);
        assert_eq!(again, caret);
    }

    /// The rows of `text` with its first block collapsed.
    fn collapsed(text: &str) -> Vec<Row> {
        let mut state = State::new(format::parse(text), None);
        state.update(Message::Collapse);
        state.rows().to_vec()
    }

    // FR-KEY-05
    #[test]
    fn a_screen_line_names_its_row_and_whether_the_column_shows_its_fold_marker() {
        let rows = collapsed("A:\n\t- b\n\t- c\nwrap this text");
        let view = outline(&rows).wrap(true);
        // `▌ A: ▸ 2`, then `wrap this` and `text`.
        assert_eq!(view.hit(11, 0, 0), Some((0, false)), "the gutter");
        assert_eq!(view.hit(11, 0, 2), Some((0, false)));
        assert_eq!(view.hit(11, 0, 4), Some((0, false)), "a space");
        assert_eq!(view.hit(11, 0, 5), Some((0, true)));
        assert_eq!(view.hit(11, 0, 7), Some((0, true)));
        assert_eq!(view.hit(11, 0, 8), Some((0, false)));
        assert_eq!(view.hit(11, 1, 3), Some((1, false)));
        assert_eq!(view.hit(11, 2, 3), Some((1, false)), "a wrapped line");
        assert_eq!(view.hit(11, 3, 3), None, "below the outline");
        assert_eq!(view.offset(1).hit(11, 0, 3), Some((1, false)));
        assert_eq!(view.offset(1).hit(11, usize::MAX, 3), None, "far below");
        assert_eq!(view.hit(2, 0, 2), Some((0, false)), "no room for any text");
        let mut colors = State::new(format::parse("- a @red"), None);
        colors.update(Message::GoTo(crate::app::Location::View(
            SpecialView::Colors,
        )));
        let grouped = colors.rows().to_vec();
        assert_eq!(outline(&grouped).hit(11, 0, 3), None, "a group's heading");
        assert_eq!(outline(&grouped).hit(11, 1, 3), Some((0, false)));
        assert_eq!(
            outline(&rows).hit(7, 0, 5),
            Some((0, false)),
            "cut short behind `…`"
        );
    }

    // FR-KEY-05
    #[test]
    fn a_fold_marker_is_found_after_text_that_reads_like_one_and_before_a_rule() {
        let rows = collapsed("x ▸ 1:\n\t- b");
        let view = outline(&rows);
        assert_eq!(view.hit(20, 0, 3), Some((0, false)), "the text's own `▸`");
        assert_eq!(view.hit(20, 0, 9), Some((0, true)));
        let rows = collapsed("---\n\t- b");
        let view = outline(&rows);
        assert_eq!(view.hit(12, 0, 3), Some((0, true)));
        assert_eq!(view.hit(12, 0, 7), Some((0, false)), "the rule");
        let rows = State::new(format::parse("- a ▸ 0"), None).rows().to_vec();
        assert_eq!(
            outline(&rows).hit(20, 0, 6),
            Some((0, false)),
            "no hidden children"
        );
        let rows = State::new(format::parse("- a @star"), None).rows().to_vec();
        assert_eq!(outline(&rows).hit(20, 0, 2), Some((0, false)));
    }

    // FR-KEY-05
    #[test]
    fn the_edited_row_shows_no_fold_marker() {
        let mut state = State::new(format::parse("a ▸ 1\n\t- b"), None);
        state.update(Message::Collapse);
        state.update(Message::EditAtEnd);
        let rows = state.rows().to_vec();
        let editor = state.editor().expect("editing");
        let view = outline(&rows).editor(Some(&editor));
        assert_eq!(view.hit(20, 0, 6), Some((0, false)));
        assert_eq!(outline(&rows).hit(20, 0, 8), Some((0, true)));
    }

    // FR-KEY-05
    #[test]
    fn a_column_of_the_editor_names_the_offset_of_the_grapheme_drawn_there() {
        let rows = State::new(format::parse("- a"), None).rows().to_vec();
        let at = |editor: &Editor, width, column| {
            editor_offset(&rows[0], editor, 0, width, ICONS, column)
        };
        let plain = editor("ab日c", 0, None);
        assert_eq!(at(&plain, 20, 0), 0, "the marker");
        assert_eq!(at(&plain, 20, 2), 0);
        assert_eq!(at(&plain, 20, 3), 1);
        assert_eq!(at(&plain, 20, 4), 2);
        assert_eq!(at(&plain, 20, 5), 2, "日 is 2 columns wide");
        assert_eq!(at(&plain, 20, 6), 5);
        assert_eq!(at(&plain, 20, 7), 6, "past the text");
        // Scrolled to the caret, the line shows `- ab  `.
        let scrolled = editor("日本語ab", 11, None);
        assert_eq!(at(&scrolled, 6, 0), 9, "the first grapheme shown");
        assert_eq!(at(&scrolled, 6, 3), 10);
        assert_eq!(at(&scrolled, 6, 5), 11);
        // Kept scrolled 5 columns with the caret moved left, the line shows `- fghij `.
        let kept = editor("abcdefghij", 8, None);
        assert_eq!(editor_offset(&rows[0], &kept, 5, 8, ICONS, 2), 5);
    }

    // FR-MODE-02
    #[test]
    fn the_outline_draws_the_edited_block_as_its_editor() {
        let mut state = State::new(format::parse("- a\n- bc"), None);
        state.update(Message::FocusNext);
        state.update(Message::EditAtEnd);
        state.update(Message::Text(crate::app::TextEdit::SelectAll));
        let rows = state.rows().to_vec();
        let editor = state.editor();
        let mut buf = Buffer::empty(Rect::new(0, 0, 7, 2));
        outline(&rows)
            .editor(editor.as_ref())
            .render(buf.area, &mut buf);
        let mut expected = Buffer::with_lines(["  - a  ", "  - bc "]);
        expected.set_style(Rect::new(4, 1, 2, 1), Style::new().reversed());
        assert_eq!(buf, expected);
    }

    // FR-TAG-03
    #[test]
    fn dates_show_as_chips_at_the_right_edge() {
        let mut expected = Buffer::with_lines([
            at_right(
                "- a",
                &format!("{} {}", chip(Icon::Start, "today"), chip(Icon::Due, "Fri")),
                34,
            ),
            at_right("- b", &chip(Icon::Overdue, "yesterday"), 34),
            at_right("- c", &chip(Icon::Start, "in 361 days"), 34),
            "- d                               ".to_owned(),
        ]);
        expected.set_style(Rect::new(21, 0, 7, 1), start_style(&THEME));
        expected.set_style(Rect::new(29, 0, 5, 1), due_style(&THEME));
        expected.set_style(Rect::new(23, 1, 11, 1), overdue_style(&THEME));
        expected.set_style(Rect::new(21, 2, 13, 1), start_style(&THEME));
        assert_eq!(
            render(
                "- a @due(2026-10-09) @start(2026-10-05)\n- b @due(2026-10-04)\n- c @start(2027-10-01) @due(x)\n- d @start",
                34,
                4
            ),
            expected
        );
    }

    // FR-TAG-03, D-40
    #[test]
    fn chips_of_done_blocks_recede_and_are_not_overdue() {
        let mut expected = Buffer::with_lines([
            at_right("P:", &chip(Icon::Due, "yesterday"), 19),
            at_right("  - a", &chip(Icon::Due, "yesterday"), 19),
        ]);
        expected.set_style(
            Rect::new(0, 0, 2, 1),
            Style::new().bold().fg(THEME.primary).dim().crossed_out(),
        );
        expected.set_style(Rect::new(8, 0, 11, 1), due_style(&THEME).dim());
        expected.set_style(Rect::new(2, 1, 3, 1), Style::new().dim());
        expected.set_style(Rect::new(8, 1, 11, 1), due_style(&THEME).dim());
        assert_eq!(
            render("P: @done @due(2026-10-04)\n\t- a @due(2026-10-04)", 19, 2),
            expected
        );
    }

    // FR-TAG-03, D-39
    #[test]
    fn chips_keep_the_band_of_the_focused_row() {
        let rows = State::new(format::parse("- a @due(2026-10-04)"), None)
            .rows()
            .to_vec();
        let mut buf = Buffer::empty(Rect::new(0, 0, 20, 1));
        outline(&rows).focused(Some(0)).render(buf.area, &mut buf);
        let mut expected =
            Buffer::with_lines([at_right("▌ - a", &chip(Icon::Overdue, "yesterday"), 20)]);
        expected.set_style(expected.area, current_line_style(&THEME));
        expected.set_style(Rect::new(0, 0, 1, 1), Style::new().fg(THEME.primary));
        expected.set_style(Rect::new(9, 0, 11, 1), overdue_style(&THEME));
        assert_eq!(buf, expected);
    }

    // FR-TAG-03, FR-MODE-02, D-47
    #[test]
    fn the_edited_block_shows_no_chips_or_icons() {
        let mut state = State::new(
            format::parse("- a @due(2026-10-05) @star @bookmark\n- b @due(2026-10-05)"),
            None,
        );
        state.update(Message::EditAtEnd);
        let rows = state.rows().to_vec();
        let editor = state.editor();
        let mut buf = Buffer::empty(Rect::new(0, 0, 20, 2));
        outline(&rows)
            .focused(Some(0))
            .editor(editor.as_ref())
            .render(buf.area, &mut buf);
        let mut expected = Buffer::with_lines([
            "▌ - a               ".to_owned(),
            at_right("  - b", &chip(Icon::Due, "today"), 20),
        ]);
        expected.set_style(Rect::new(0, 0, 20, 1), current_line_style(&THEME));
        expected.set_style(Rect::new(0, 0, 1, 1), Style::new().fg(THEME.accent));
        expected.set_style(Rect::new(13, 1, 7, 1), due_style(&THEME));
        assert_eq!(
            buf, expected,
            "the marker is in the accent while editing (D-51)"
        );
    }

    // FR-UI-05
    #[test]
    fn with_wrap_off_text_that_does_not_fit_ends_in_an_ellipsis_and_rows_below_are_clipped() {
        let expected = Buffer::with_lines(["- ab…", "- d  "]);
        assert_eq!(render("- abcdef\n- d\n- e", 5, 2), expected);
    }

    // D-30, D-39
    #[test]
    fn marks_the_focused_row_in_the_gutter_on_a_band_without_changing_its_text() {
        let mut expected = Buffer::with_lines(["  - a", "▌ - b", "  - c"]);
        expected.set_style(Rect::new(0, 1, 5, 1), current_line_style(&THEME));
        expected.set_style(Rect::new(0, 1, 1, 1), Style::new().fg(THEME.primary));
        assert_eq!(render_scrolled(0, Some(1), Rect::new(0, 0, 5, 3)), expected);
    }

    // D-39, D-125
    #[test]
    fn the_band_keeps_every_text_style_of_each_block_kind() {
        let rows = State::new(
            format::parse("P:\n- a @done\nn\nS @section\n---\nhttps://x.y @url"),
            None,
        )
        .rows()
        .to_vec();
        let area = Rect::new(0, 0, 12, 6);
        let mut plain = Buffer::empty(area);
        outline(&rows).render(area, &mut plain);
        for index in 0..rows.len() {
            let mut focused = Buffer::empty(area);
            outline(&rows)
                .focused(Some(index))
                .render(area, &mut focused);
            let y = u16::try_from(index).unwrap();
            for x in GUTTER_WIDTH..area.width {
                let (cell, before) = (&focused[(x, y)], &plain[(x, y)]);
                assert_eq!(
                    (cell.symbol(), cell.fg, cell.modifier, cell.bg),
                    (
                        before.symbol(),
                        if before.fg == Color::Reset {
                            THEME.band_text
                        } else {
                            before.fg
                        },
                        before.modifier,
                        THEME.current_line
                    ),
                    "row {index}, column {x}: text in no color of its own takes the band's"
                );
            }
        }
    }

    #[test]
    fn starts_at_the_offset_and_marks_relative_to_it() {
        let area = Rect::new(2, 1, 6, 2);
        let mut expected = Buffer::with_lines(["  - c ", "▌ - d "]);
        expected.area = area;
        expected.set_style(Rect::new(2, 2, 6, 1), current_line_style(&THEME));
        expected.set_style(Rect::new(2, 2, 1, 1), Style::new().fg(THEME.primary));
        assert_eq!(render_scrolled(2, Some(3), area), expected);
    }

    // FR-OPS-01, ui.md §2
    #[test]
    fn marks_each_selected_row_with_a_dimmer_marker_and_no_band() {
        let mut state = State::new(format::parse("- a\n- b\n- c"), None);
        state.update(Message::Select(SelectionChange::ExtendDown));
        let rows = state.rows().to_vec();
        let area = Rect::new(0, 0, 5, 3);
        let mut buf = Buffer::empty(area);
        outline(&rows).focused(Some(1)).render(area, &mut buf);
        let mut expected = Buffer::with_lines(["▌ - a", "▌ - b", "  - c"]);
        expected.set_style(Rect::new(0, 1, 5, 1), current_line_style(&THEME));
        expected.set_style(Rect::new(0, 1, 1, 1), Style::new().fg(THEME.primary));
        expected.set_style(Rect::new(0, 0, 1, 1), selection_style(&THEME));
        assert_eq!(buf, expected);
    }

    #[test]
    fn focus_outside_the_view_is_not_marked() {
        let expected = Buffer::with_lines(["  - b ", "  - c "]);
        assert_eq!(render_scrolled(1, Some(0), Rect::new(0, 0, 6, 2)), expected);
        assert_eq!(render_scrolled(1, Some(3), Rect::new(0, 0, 6, 2)), expected);
        assert_eq!(render_scrolled(1, None, Rect::new(0, 0, 6, 2)), expected);
    }

    #[test]
    fn empty_outline_draws_nothing() {
        assert_eq!(render("", 4, 1), Buffer::with_lines(["    "]));
    }

    /// The text of each line of `buf`, without trailing blanks.
    fn lines(buf: &Buffer) -> Vec<String> {
        (0..buf.area.height)
            .map(|y| {
                (0..buf.area.width)
                    .map(|x| buf[(x, y)].symbol())
                    .collect::<String>()
                    .trim_end()
                    .to_owned()
            })
            .collect()
    }

    /// Draws `text` with wrap on in a `width` × `height` area, the gutter included, focusing row
    /// `focused` and starting at line `offset`.
    fn wrapped(text: &str, width: u16, height: u16, focused: usize, offset: usize) -> Buffer {
        let rows = State::new(format::parse(text), None).rows().to_vec();
        let mut buf = Buffer::empty(Rect::new(0, 0, width, height));
        outline(&rows)
            .wrap(true)
            .focused(Some(focused))
            .offset(offset)
            .render(buf.area, &mut buf);
        buf
    }

    // FR-UI-05, FR-TAG-03
    #[test]
    fn wrapped_text_goes_on_under_where_it_starts_and_stops_before_the_chips() {
        let buf = wrapped(
            "P:\n\t- buy milk and eggs @due(2026-10-05)\n\tnotes on the long trip\n- end",
            22,
            6,
            3,
            0,
        );
        assert_eq!(
            lines(&buf),
            [
                "  P:",
                &at_right("    - buy milk", &chip(Icon::Due, "today"), 22),
                "      and eggs",
                "    notes on the long",
                "    trip",
                "▌ - end",
            ]
        );
    }

    // FR-UI-05, D-30, D-39, D-48
    #[test]
    fn every_line_of_a_wrapped_block_gets_its_marker_band_and_tint() {
        let buf = wrapped("- aaa bbb @red\n- c", 9, 3, 0, 0);
        assert_eq!(lines(&buf), ["▌ - aaa", "▌   bbb", "  - c"]);
        for y in 0..2 {
            assert_eq!(buf[(0, y)].fg, THEME.primary, "line {y}");
            assert_eq!(buf[(0, y)].bg, THEME.current_line, "line {y}");
            assert_eq!(buf[(4, y)].bg, THEME.tint(TagColor::Red, true), "line {y}");
        }
        assert_eq!(buf[(0, 2)].bg, Color::Reset);
    }

    // FR-UI-05, N-PERF-02
    #[test]
    fn kept_lines_draw_and_measure_as_rows_laid_out_afresh() {
        let mut kept = KeptLines::default();
        for text in ["- aaa bbb ccc @due(2026-10-05)\n- d", "- aaa bbb\n- d"] {
            let rows = State::new(format::parse(text), None).rows().to_vec();
            for wrap in [true, false] {
                let view = outline(&rows).wrap(wrap).focused(Some(0)).offset(1);
                let draw = |view: OutlineView| {
                    let mut buf = Buffer::empty(Rect::new(0, 0, 18, 3));
                    view.render(buf.area, &mut buf);
                    buf
                };
                kept.next_frame();
                for _ in 0..2 {
                    assert_eq!(draw(view.kept(&kept)), draw(view), "{text:?}, wrap {wrap}");
                    let drawn = (wrap, TODAY, ICONS, *THEME);
                    let (lines, _) = kept.get(&rows[0], 16, drawn, Default::default);
                    assert!(!lines.is_empty(), "the drawn row is kept");
                    assert_eq!(view.kept(&kept).heights(18), view.heights(18));
                    assert_eq!(view.kept(&kept).hit(18, 0, 4), view.hit(18, 0, 4));
                }
            }
        }
    }

    // FR-UI-05
    #[test]
    fn a_wrapped_view_starts_at_its_offset_inside_a_block() {
        let buf = wrapped("- aaa bbb ccc\n- d", 9, 2, 1, 1);
        assert_eq!(lines(&buf), ["    bbb", "    ccc"]);
        assert_eq!(buf[(0, 0)].symbol(), " ", "the focused block starts below");
    }

    // FR-UI-05, FR-MODE-02
    #[test]
    fn heights_count_the_lines_of_each_row_and_one_for_the_edited_row() {
        let mut state = State::new(format::parse("- aaa bbb ccc\n- d\n- eee fff"), None);
        let rows = state.rows().to_vec();
        let view = outline(&rows);
        assert_eq!(view.heights(9), [1, 1, 1], "wrap off");
        assert_eq!(view.wrap(true).heights(9), [3, 1, 2]);
        state.update(Message::EditAtEnd);
        let editor = state.editor();
        let rows = state.rows().to_vec();
        let view = outline(&rows).wrap(true).editor(editor.as_ref());
        assert_eq!(view.heights(9), [1, 1, 2]);
        assert_eq!(view.heights(0), [1, 1, 1], "no room for text");
        assert_eq!(view.wrap(false).heights(9), [1, 1, 1], "wrap off");
    }

    // FR-UI-05, D-80
    #[test]
    fn heights_count_the_lines_of_a_groups_heading_wrapped_or_not() {
        let mut state = State::new(
            format::parse("- a @due(2026-10-06)\n- b @due(2026-10-07)\n- c @due(2026-10-07)"),
            None,
        );
        state.update(Message::Tick {
            now: std::time::Duration::ZERO,
            today: TODAY,
        });
        state.update(Message::GoTo(crate::app::Location::View(
            crate::app::SpecialView::Upcoming,
        )));
        let rows = state.rows().to_vec();
        for wrap in [false, true] {
            assert_eq!(outline(&rows).wrap(wrap).heights(20), [2, 3, 1]);
        }
    }

    // FR-UI-05, FR-TAG-03
    #[test]
    fn with_wrap_off_text_ends_in_an_ellipsis_before_the_chips() {
        assert_eq!(
            lines(&render("- buy milk and eggs @due(2026-10-05)", 20, 1)),
            [at_right("- buy milk …", &chip(Icon::Due, "today"), 20)]
        );
    }

    // FR-TAG-04, ui.md §2: the flag, star and bookmark are the only sign of their tags, so text
    // too long for its room is cut before them, as before the chips.
    #[test]
    fn with_wrap_off_text_ends_in_an_ellipsis_before_the_flag_star_and_bookmark() {
        let [flag, star, bookmark] =
            [Icon::Flag, Icon::Star, Icon::Bookmark].map(|icon| icon.glyph(ICONS));
        assert_eq!(
            lines(&render(
                "- buy milk and eggs @flag @star @bookmark @due(2026-10-05)",
                20,
                1
            )),
            [at_right(
                &format!("- buy… {flag} {star} {bookmark}"),
                &chip(Icon::Due, "today"),
                20
            )]
        );
        assert_eq!(
            lines(&render(
                "P:\n\t- buy milk and eggs @star\n\t- a @flag",
                12,
                3
            )),
            [
                "P:".to_owned(),
                format!("  - buy m… {star}"),
                format!("  - a {flag}")
            ],
        );
        assert_eq!(
            lines(&render("--- A divider's long title --- @bookmark", 16, 1)),
            [format!(" A divider's … {bookmark}")],
            "a titled divider keeps its bookmark too"
        );
        assert_eq!(
            lines(&render("- buy milk @flag @star", 4, 1)),
            ["- b…"],
            "with no room for the text the icons are cut as before"
        );
    }

    // ui.md §1
    #[test]
    fn a_path_too_long_for_its_room_keeps_its_end_behind_an_ellipsis() {
        let path = "/home/ann/notes/a.taskpaper";
        assert_eq!(fitted_path(path, 27), path, "it fits");
        assert_eq!(fitted_path(path, 40), path);
        assert_eq!(fitted_path(path, 26), "…ome/ann/notes/a.taskpaper");
        assert_eq!(fitted_path(path, 13), "…/a.taskpaper");
        assert_eq!(fitted_path(path, 12), "…a.taskpaper");
        assert_eq!(fitted_path(path, 1), "…");
        assert_eq!(fitted_path(path, 0), "…", "the ellipsis stays");
        assert_eq!(
            fitted_path("/x/日本.taskpaper", 13),
            "…本.taskpaper",
            "a wide character is kept whole or not at all"
        );
        assert_eq!(fitted_path("/x/日本.taskpaper", 12), "….taskpaper");
    }

    /// The spans `file_status` draws, as text and style.
    fn status(
        save: SaveState,
        access: Access,
        confirming_quit: bool,
        notice: Option<&Notice>,
    ) -> Vec<(String, Style)> {
        let notice = notice.map(|notice| notice_span(notice, None, usize::MAX, &THEME));
        file_status(save, access, false, confirming_quit, notice, ICONS, &THEME)
            .into_iter()
            .map(|span| (span.content.into_owned(), span.style))
            .collect()
    }

    fn plain(text: &str) -> (String, Style) {
        (text.to_owned(), Style::new())
    }

    // FR-DOC-02
    #[test]
    fn the_file_status_marks_unsaved_changes_and_a_failed_save() {
        let rw = Access::ReadWrite;
        assert_eq!(status(SaveState::Saved, rw, false, None), []);
        assert_eq!(status(SaveState::Unsaved, rw, false, None), [plain(" ●")]);
        let failed = SaveState::Failed {
            reason: "disk full",
        };
        assert_eq!(
            status(failed, rw, false, None),
            [
                plain(" ●"),
                plain(" "),
                ("save failed: disk full".to_owned(), error_style(&THEME))
            ]
        );
        assert_eq!(
            status(failed, rw, true, None),
            [
                plain(" ●"),
                plain(" "),
                (
                    "Ctrl+Q again quits without saving".to_owned(),
                    Style::new().bold()
                ),
                plain(" · "),
                ("save failed: disk full".to_owned(), error_style(&THEME))
            ],
            "the question comes before the error, which may not fit"
        );
    }

    // FR-DOC-07
    #[test]
    fn the_file_status_shows_read_only_and_a_failed_backup() {
        let notice = Notice::BackupFailed {
            reason: "no space".to_owned(),
        };
        assert_eq!(
            status(SaveState::Saved, Access::ReadOnly, false, Some(&notice)),
            [
                plain(" · read-only"),
                plain(" · "),
                ("backup failed: no space".to_owned(), warning_style(&THEME))
            ]
        );
        assert_eq!(error_style(&THEME), Style::new().red().bold());
        assert_eq!(warning_style(&THEME), Style::new().yellow());
    }

    // OQ-25
    #[test]
    fn the_file_status_hints_that_tags_are_set_with_commands() {
        assert_eq!(
            status(
                SaveState::Saved,
                Access::ReadWrite,
                false,
                Some(&Notice::TypedTag)
            ),
            [
                plain(" · "),
                (
                    "Tags are set in Edit Node (e)".to_owned(),
                    warning_style(&THEME)
                )
            ]
        );
        assert_eq!(
            status(
                SaveState::Saved,
                Access::ReadWrite,
                false,
                Some(&Notice::TypedTagInNodeEditor)
            )[1],
            (
                "Tags are set in the Tags rows below".to_owned(),
                warning_style(&THEME)
            ),
            "in the dialog that sets them"
        );
    }

    // file-io.md §1, FR-OPS-08
    #[test]
    fn the_file_status_shows_a_refused_or_failed_edit() {
        let rw = Access::ReadWrite;
        assert_eq!(
            status(SaveState::Saved, rw, false, Some(&Notice::ReadOnly)),
            [
                plain(" · "),
                (
                    "cannot edit a read-only file".to_owned(),
                    warning_style(&THEME)
                )
            ]
        );
        let failed = Notice::EditFailed {
            reason: "it changed".to_owned(),
        };
        assert_eq!(
            status(SaveState::Saved, rw, false, Some(&failed)),
            [
                plain(" · "),
                ("edit failed: it changed".to_owned(), error_style(&THEME))
            ]
        );
    }

    // D-156
    #[test]
    fn the_status_line_names_the_settings_with_problems() {
        for (file, problems, expected) in [
            (
                "config.toml",
                vec!["a".to_owned(), "b".to_owned()],
                "config.toml: a; b",
            ),
            ("tui-themes", vec!["a".to_owned()], "tui-themes: a"),
        ] {
            let notice = Notice::ConfigProblems(SettingsProblems { file, problems });
            assert_eq!(
                status(SaveState::Saved, Access::ReadWrite, false, Some(&notice)),
                [plain(" · "), (expected.to_owned(), warning_style(&THEME))]
            );
        }
    }

    // F-FILE-06
    #[test]
    fn the_file_status_marks_a_file_gone_from_disk_and_external_change_notices() {
        let rw = Access::ReadWrite;
        assert_eq!(
            file_status(SaveState::Saved, rw, true, false, None, ICONS, &THEME)
                .into_iter()
                .map(|span| span.content.into_owned())
                .collect::<Vec<_>>(),
            [" · not on disk"]
        );
        let copy = std::path::PathBuf::from("/b/c.taskpaper");
        for (notice, expected) in [
            (Notice::Reloaded, plain("Reloaded (changed on disk)")),
            (
                Notice::BlanksLifted,
                plain("Empty lines at the end moved to the top level"),
            ),
            (
                Notice::PlaceholderFilled,
                plain("An empty line with blocks under it now reads …"),
            ),
            (
                Notice::WhitespaceTrimmed,
                plain("Spaces at the start of a line removed"),
            ),
            (Notice::Bookmark { added: true }, plain("Bookmarked")),
            (Notice::Bookmark { added: false }, plain("Bookmark removed")),
            (Notice::NoWeather, plain("No weather in summer")),
            (
                Notice::QuickAdded {
                    project: "INBOX".to_owned(),
                },
                plain("Added to INBOX"),
            ),
            (Notice::CommentAdded, plain("Comment added")),
            (
                Notice::Count {
                    blocks: 1,
                    words: 2,
                },
                plain("1 block, 2 words"),
            ),
            (
                Notice::Count {
                    blocks: 0,
                    words: 1,
                },
                plain("0 blocks, 1 word"),
            ),
            (
                Notice::NotSections { skipped: 2 },
                (
                    "Only text can be a section: 2 skipped".to_owned(),
                    warning_style(&THEME),
                ),
            ),
            (
                Notice::KeptMine { copy: copy.clone() },
                plain("Kept mine; theirs is in /b/c.taskpaper"),
            ),
            (
                Notice::TookTheirs { copy },
                plain("Took theirs; mine is in /b/c.taskpaper"),
            ),
            (
                Notice::OpenUrlFailed {
                    url: "https://a.b".to_owned(),
                    reason: "not found".to_owned(),
                },
                (
                    "cannot open https://a.b: not found".to_owned(),
                    error_style(&THEME),
                ),
            ),
            (
                Notice::CannotTakeTheirs {
                    reason: "not UTF-8".to_owned(),
                },
                (
                    "cannot take theirs: not UTF-8".to_owned(),
                    error_style(&THEME),
                ),
            ),
        ] {
            assert_eq!(
                status(SaveState::Saved, rw, false, Some(&notice)),
                [plain(" · "), expected]
            );
        }
    }

    // D-141
    #[test]
    fn the_inbox_notices_name_the_inbox_project_or_how_to_choose_one() {
        for (notice, expected) in [
            (
                Notice::NoInbox,
                "No inbox project: use Select Inbox Project",
            ),
            (Notice::NoProjects, "No projects"),
            (
                Notice::Inbox {
                    project: Some("Errands".to_owned()),
                },
                "Inbox: Errands",
            ),
            (Notice::Inbox { project: None }, "No inbox project now"),
        ] {
            assert_eq!(
                status(SaveState::Saved, Access::ReadWrite, false, Some(&notice)),
                [plain(" · "), plain(expected)]
            );
        }
    }

    /// Draws the conflict prompt for unsaved changes over a blank `width` × `height` screen.
    fn prompt(diff: Option<&[DiffLine]>, scroll: usize, width: u16, height: u16) -> Buffer {
        let mut buf = Buffer::empty(Rect::new(0, 0, width, height));
        ConflictPrompt::new(diff, scroll, true, &THEME).render(buf.area, &mut buf);
        buf
    }

    // OQ-16
    #[test]
    fn the_conflict_prompt_names_the_choices_in_a_box_in_the_middle() {
        let mut expected = Buffer::with_lines([
            "                                                                                  ",
            " ┌ The file changed on disk ────────────────────────────────────────────────────┐ ",
            " │Your changes are not saved yet.                                               │ ",
            " │Ctrl+K keep mine · Ctrl+R take theirs · Ctrl+L show diff                      │ ",
            " └──────────────────────────────────────────────────────────────────────────────┘ ",
            "                                                                                  ",
        ]);
        for x in [2, 21, 42] {
            expected.set_style(Rect::new(x, 3, 6, 1), Style::new().bold());
        }
        assert_eq!(prompt(None, 0, 82, 6), expected);
        let mut covered = Buffer::with_lines(vec!["x".repeat(82); 6]);
        ConflictPrompt::new(None, 0, true, &THEME).render(covered.area, &mut covered);
        assert_eq!(covered[(0, 0)].symbol(), "x");
        assert_eq!(
            covered[(50, 2)].symbol(),
            " ",
            "the box hides what is under it"
        );
    }

    // file-io.md §3, D-99
    #[test]
    fn the_conflict_prompt_without_unsaved_changes_says_the_file_is_not_utf8() {
        let mut buf = Buffer::empty(Rect::new(0, 0, 82, 6));
        ConflictPrompt::new(None, 0, false, &THEME).render(buf.area, &mut buf);
        let row = (0..82).map(|x| buf[(x, 2)].symbol()).collect::<String>();
        assert_eq!(
            row,
            format!(
                " │{:78}│ ",
                "The file on disk is not UTF-8, so it cannot be reloaded."
            )
        );
    }

    // OQ-16
    #[test]
    fn the_conflict_prompt_lists_the_diff_from_the_scrolled_line() {
        let diff = [
            DiffLine::Same("one".to_owned()),
            DiffLine::Disk("two".to_owned()),
            DiffLine::Mine("TWO".to_owned()),
            DiffLine::Gap,
            DiffLine::Same("nine".to_owned()),
        ];
        let buf = prompt(Some(&diff), 1, 60, 7);
        let row = |y: u16| -> String { (0..60).map(|x| buf[(x, y)].symbol()).collect::<String>() };
        let inside = |text: &str| format!("│{text:58}│");
        assert_eq!(
            row(0),
            format!("┌ The file changed on disk {}┐", "─".repeat(32))
        );
        assert_eq!(row(1), inside("- on disk  + yours"));
        assert_eq!(row(2), inside("- two"));
        assert_eq!(row(3), inside("+ TWO"));
        assert_eq!(row(4), inside("⋯"));
        assert_eq!(
            row(5),
            inside("Ctrl+K keep mine · Ctrl+R take theirs · Ctrl+L hide diff")
        );
        assert_eq!(buf[(1, 2)].fg, Color::Red);
        assert_eq!(buf[(1, 3)].fg, Color::Green);
        assert_eq!(buf[(1, 4)].fg, Color::DarkGray);
        assert_eq!(ConflictPrompt::diff_rows(Rect::new(0, 0, 60, 7)), 3);
        assert_eq!(ConflictPrompt::diff_rows(Rect::new(0, 0, 100, 50)), 16);
        assert_eq!(ConflictPrompt::diff_rows(Rect::new(0, 0, 60, 3)), 0);
        assert_eq!(
            ConflictPrompt::diff_rows(Rect::new(0, 0, 30, 7)),
            1,
            "the keys take three lines 30 columns wide"
        );
        let same = prompt(Some(&diff), 0, 60, 7);
        assert_eq!(same[(1, 2)].symbol(), " ");
        assert_eq!(same[(3, 2)].symbol(), "o");
    }

    // file-io.md §3, ui.md §1
    #[test]
    fn a_narrow_conflict_prompt_wraps_its_lines_to_show_every_key() {
        let rows = |buf: &Buffer| -> Vec<String> {
            (0..buf.area.height)
                .map(|y| (0..buf.area.width).map(|x| buf[(x, y)].symbol()).collect())
                .collect()
        };
        assert_eq!(
            rows(&prompt(None, 0, 28, 8)),
            [
                "                            ",
                "┌ The file changed on disk ┐",
                "│Your changes are not saved│",
                "│yet.                      │",
                "│Ctrl+K keep mine          │",
                "│Ctrl+R take theirs        │",
                "│Ctrl+L show diff          │",
                "└──────────────────────────┘",
            ]
        );
        assert_eq!(
            rows(&prompt(None, 0, 40, 6))[3..5],
            [
                "│Ctrl+K keep mine · Ctrl+R take theirs │",
                "│Ctrl+L show diff                      │",
            ],
            "as many keys to a line as fit"
        );
        assert_eq!(
            rows(&prompt(None, 0, 36, 7))[3],
            format!("│{:34}│", "Ctrl+K keep mine"),
            "with the separator between them two keys would not fit"
        );
        assert_eq!(
            rows(&prompt(None, 0, 14, 13))[5..11],
            [
                "│Ctrl+K keep │",
                "│mine        │",
                "│Ctrl+R take │",
                "│theirs      │",
                "│Ctrl+L show │",
                "│diff        │",
            ],
            "a key with more to say than a line wraps under itself"
        );
        let short = rows(&prompt(None, 0, 28, 4));
        assert_eq!(
            short[1..3],
            [
                "│Ctrl+K keep mine          │",
                "│Ctrl+R take theirs        │"
            ],
            "the keys go before the message when there is no room for both"
        );
    }

    // file-io.md §3, ui.md §1
    #[test]
    fn a_conflict_copys_path_reads_home_as_a_tilde_and_gives_up_its_start_first() {
        let home = Path::new("/home/u");
        let kept = Notice::KeptMine {
            copy: std::path::PathBuf::from("/home/u/backups/f-1/2026-conflict.taskpaper"),
        };
        let shown = |notice: &Notice, room| notice_span(notice, Some(home), room, &THEME).content;
        assert_eq!(
            shown(&kept, usize::MAX),
            "Kept mine; theirs is in ~/backups/f-1/2026-conflict.taskpaper"
        );
        let prefix = "Kept mine; theirs is in ".len();
        assert_eq!(
            shown(&kept, prefix + 28),
            "Kept mine; theirs is in …f-1/2026-conflict.taskpaper"
        );
        assert_eq!(
            shown(&kept, 10),
            "Kept mine; theirs is in …",
            "the line cuts the rest"
        );
        let failed = Notice::ConflictCopyFailed {
            folder: Some(std::path::PathBuf::from("/home/u/backups")),
            reason: "Not a directory".to_owned(),
        };
        assert_eq!(
            shown(&failed, usize::MAX),
            "conflict copy failed in ~/backups: Not a directory",
            "the folder that failed reads home as ~ too"
        );
        let failed = Notice::ConflictCopyFailed {
            folder: None,
            reason: "disk full".to_owned(),
        };
        let span = notice_span(&failed, Some(home), usize::MAX, &THEME);
        assert_eq!(span.content, "conflict copy failed: disk full");
        assert_eq!(span.style, error_style(&THEME));
        let took = Notice::TookTheirs {
            copy: std::path::PathBuf::from("/elsewhere/c.taskpaper"),
        };
        assert_eq!(
            shown(&took, usize::MAX),
            "Took theirs; mine is in /elsewhere/c.taskpaper"
        );
        assert_eq!(
            shown(&took, "Took theirs; mine is in ".len() + 14),
            "Took theirs; mine is in …e/c.taskpaper"
        );
    }

    /// The lines of `text` drawn 30 columns wide with `icons`, every block with children
    /// collapsed, and the column where its first block's text starts.
    fn drawn_with(icons: IconSet, text: &str) -> (Vec<String>, usize) {
        let mut state = State::new(format::parse(text), None);
        state.update(Message::CollapseAll);
        let rows = state.rows().to_vec();
        let mut buf = Buffer::empty(Rect::new(0, 0, 30 + GUTTER_WIDTH, 4));
        OutlineView::new(&rows, TODAY, &THEME)
            .icons(icons)
            .render(buf.area, &mut buf);
        let lines = lines(&buf)
            .into_iter()
            .map(|line| line.chars().skip(2).collect())
            .collect();
        (lines, text_column(&rows[0], icons))
    }

    // FR-UI-09, FR-UI-10, ui.md §3, §7
    #[test]
    fn markers_icons_and_chips_come_from_the_icon_set() {
        let text = "- d @done @due(2026-10-05)\n- t @star @bookmark\nP:\n\t- c";
        let (nerd, column) = drawn_with(IconSet::Nerd, text);
        assert_eq!(
            nerd,
            [
                at_right("✔ d", "\u{f166c} today", 30),
                "- t \u{f04ce} \u{f00c0}".to_owned(),
                "P: ▸ 1".to_owned(),
                String::new(),
            ]
        );
        assert_eq!(column, 2);
        let (ascii, column) = drawn_with(IconSet::Ascii, text);
        assert_eq!(
            ascii,
            [
                at_right("[x] d", "@ today", 30),
                "- t * #".to_owned(),
                "P: > 1".to_owned(),
                String::new(),
            ]
        );
        assert_eq!(column, 4, "the text starts after `[x] `");
    }

    // FR-UI-10, ui.md §3
    #[test]
    fn the_home_crumb_today_header_and_unsaved_mark_come_from_the_icon_set() {
        let crumbs = ["Work".to_owned()];
        assert_eq!(
            breadcrumbs(&crumbs, 20, IconSet::Nerd).to_string(),
            "\u{f02dc} › Work"
        );
        assert_eq!(
            breadcrumbs(&crumbs, 20, IconSet::Ascii).to_string(),
            "~ › Work"
        );
        assert_eq!(
            view_header(SpecialView::Today, TODAY, IconSet::Ascii, &THEME).to_string(),
            "O Today, Oct 5, 2026"
        );
        let unsaved = |icons| {
            file_status(
                SaveState::Unsaved,
                Access::ReadWrite,
                false,
                false,
                None,
                icons,
                &THEME,
            )
            .iter()
            .map(|span| span.content.to_string())
            .collect::<String>()
        };
        assert_eq!(unsaved(IconSet::Nerd), " \u{f09de}");
        assert_eq!(unsaved(IconSet::Unicode), " ●");
        assert_eq!(unsaved(IconSet::Ascii), " *");
    }

    // FR-NAV-05, FR-OPS-05, ui.md §7, D-59, D-70
    #[test]
    fn a_block_in_the_finders_shows_its_types_icon_a_task_its_marker_and_the_root_the_home_icon() {
        let document = format::parse("P:\n\t- t\n\tn\n\tS @section\n\t- d @done");
        let ids: Vec<ItemId> = blocks::each_child(&document, document.root())
            .flat_map(|project| {
                std::iter::once(project.id())
                    .chain(blocks::each_child(&document, project.id()).map(|block| block.id()))
            })
            .collect();
        let icons: Vec<Icon> = std::iter::once(document.root())
            .chain(ids)
            .map(|id| block_icon(&document, id).0)
            .collect();
        assert_eq!(
            icons,
            [
                Icon::Home,
                Icon::Project,
                Icon::TaskMarker,
                Icon::Note,
                Icon::Section,
                Icon::DoneTask
            ]
        );
    }

    // D-70
    #[test]
    fn a_bookmarked_blocks_text_in_the_finders_is_in_the_primary_color() {
        let document = format::parse("A: @bookmark\nB:");
        let styles: Vec<Style> = blocks::each_child(&document, document.root())
            .map(|block| block_text_style(&document, block.id(), &THEME))
            .collect();
        assert_eq!(styles, [Style::new().fg(THEME.primary), Style::new()]);
        assert_eq!(
            block_text_style(&document, document.root(), &THEME),
            Style::new()
        );
    }
}

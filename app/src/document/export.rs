//! Blocks with their subtrees as Markdown, for Copy As Markdown
//! ([editing.md §4.1](../../../docs/specs/editing.md#41-copy-as-markdown-fr-ops-11-d-165), D-165): projects and
//! sections as headings while only headings hold them, tasks as GitHub task list items, text as
//! paragraphs or list items, and each block's note and comments as a block quote under it.

use super::{
    attachments,
    blocks::{self, Attachment, Block, BlockKind},
    comments,
    format::tags::{self, Tag},
    model::{Document, Item, ItemId},
};

/// The deepest heading Markdown has; a project or section deeper than that is a list item.
const DEEPEST: usize = 6;

/// What a list nests its items by, as GitHub and `CommonMark` read `- ` items.
const INDENT: &str = "  ";

/// The blocks `tops`, none inside another and in document order, with their subtrees as
/// Markdown, each line ended by `\n`; `shown` are the kinds of attachment turned on, whose
/// content goes under its block (attachments.md §6). Lines that are not blocks of `document`
/// are left out.
#[must_use]
pub fn markdown(document: &Document, tops: &[ItemId], shown: &[Attachment]) -> String {
    let mut writer = Writer {
        document,
        shown,
        lines: Vec::new(),
        listing: false,
    };
    for (block, item) in tops
        .iter()
        .filter_map(|&id| Some((blocks::block(document, id)?, document.get(id)?)))
    {
        writer.top(&block, item, 1);
    }
    let mut text = writer.lines.join("\n");
    if !text.is_empty() {
        text.push('\n');
    }
    text
}

/// The Markdown written so far.
struct Writer<'a> {
    document: &'a Document,
    shown: &'a [Attachment],
    lines: Vec<String>,
    /// Whether the last line belongs to a list, which a next item continues without a blank line.
    listing: bool,
}

impl<'a> Writer<'a> {
    /// The block `block`, whose line is `item`, at the top or among the children of a heading of
    /// level `level - 1`.
    fn top(&mut self, block: &Block, item: &Item, level: usize) {
        if block.kind() == BlockKind::Task || (heading(block) && level > DEEPEST) {
            self.item(block, item, 0);
            return;
        }
        if block.divider() {
            self.start(false);
            self.lines.push("---".to_owned());
            let title = blocks::divider_title(item.display_text()).unwrap_or_default();
            if !title.is_empty() {
                self.start(false);
                self.lines.push(format!("**{title}**"));
            }
            return;
        }
        let quote = self.quote(block);
        let children = self.children(block);
        if heading(block) {
            self.start(false);
            let hashes = "#".repeat(level);
            self.lines
                .push(format!("{hashes} {}", title(item, block, false)));
            self.paragraph(quote);
            for (child, line) in &children {
                self.top(child, line, level + 1);
            }
            return;
        }
        let text = title(item, block, false);
        if !text.is_empty() {
            self.paragraph(vec![text]);
        }
        self.paragraph(quote);
        for (child, line) in &children {
            self.item(child, line, 0);
        }
    }

    /// The block `block`, whose line is `item`, as a list item nested `depth` deep, with its
    /// subtree under it; a blank line without children or attachments is left out.
    fn item(&mut self, block: &Block, item: &Item, depth: usize) {
        let quote = self.quote(block);
        let children = self.children(block);
        let text = if block.divider() {
            match blocks::divider_title(item.display_text()) {
                Some(title) if !title.is_empty() => format!("--- {title} ---"),
                _ => "---".to_owned(),
            }
        } else {
            title(item, block, heading(block))
        };
        if text.is_empty() && quote.is_empty() && children.is_empty() {
            return;
        }
        if depth == 0 {
            self.start(true);
        }
        let checkbox = match block.kind() {
            BlockKind::Task if block.done() => "[x] ",
            BlockKind::Task => "[ ] ",
            BlockKind::Project | BlockKind::Text => "",
        };
        let indent = INDENT.repeat(depth);
        self.lines
            .push(format!("{indent}- {checkbox}{text}").trim_end().to_owned());
        let inner = INDENT.repeat(depth + 1);
        self.lines
            .extend(quote.into_iter().map(|line| format!("{inner}{line}")));
        for (child, line) in &children {
            self.item(child, line, depth + 1);
        }
    }

    /// The child blocks of the block `block` with their lines.
    fn children(&self, block: &Block) -> Vec<(Block, &'a Item)> {
        blocks::children(self.document, block.id())
            .into_iter()
            .filter_map(|child| {
                let line = self.document.get(child.id())?;
                Some((child, line))
            })
            .collect()
    }

    /// `lines` as one paragraph or block quote outside a list, after a blank line; none when
    /// empty.
    fn paragraph(&mut self, lines: Vec<String>) {
        if !lines.is_empty() {
            self.start(false);
            self.lines.extend(lines);
        }
    }

    /// Starts a part of the text: a list item when `list`, which follows a list's last line
    /// directly, else anything else, which a blank line separates from what comes before.
    fn start(&mut self, list: bool) {
        if !self.lines.is_empty() && (!list || !self.listing) {
            self.lines.push(String::new());
        }
        self.listing = list;
    }

    /// The block quote of the block `block`'s attachments that are turned on: its note's lines
    /// as written, then its comments under a **Comments** label, one list item each with its
    /// timestamp in italics, in the order the file keeps them; empty without any.
    fn quote(&self, block: &Block) -> Vec<String> {
        let content = |kind| {
            if self.shown.contains(&kind) {
                attachments::content(self.document, block.id(), kind)
            } else {
                Vec::new()
            }
        };
        let mut lines: Vec<String> = content(Attachment::Note)
            .iter()
            .map(|line| quoted(line))
            .collect();
        let comments = content(Attachment::Comments);
        if !comments.is_empty() {
            if !lines.is_empty() {
                lines.push(">".to_owned());
            }
            lines.push("> **Comments**".to_owned());
            lines.extend(comments.iter().map(|line| {
                let comment = comments::comment(line);
                match comment.stamp {
                    Some(stamp) => format!("> - *{stamp}* {}", comment.text),
                    None => format!("> - {}", comment.text),
                }
            }));
        }
        lines
    }
}

/// Whether the block `block` reads as a heading: a project or a section (FR-BLK-04).
fn heading(block: &Block) -> bool {
    block.kind() == BlockKind::Project || block.section()
}

/// `line` inside a block quote.
fn quoted(line: &str) -> String {
    if line.is_empty() {
        ">".to_owned()
    } else {
        format!("> {line}")
    }
}

/// The text of the line `item` of the block `block` as Markdown: a link to its `@url` address,
/// struck through when it is a done project or text block (a task shows done by its checkbox),
/// in bold when `bold`; then the tags the app does not read, as written, and its star, flag
/// and dates as the Obsidian Tasks plugin writes them.
fn title(item: &Item, block: &Block, bold: bool) -> String {
    let mut text = item.display_text().to_owned();
    let url = blocks::url_tag(item);
    if let Some(address) = url {
        text = if text.is_empty() {
            format!("<{address}>")
        } else {
            format!("[{text}]({address})")
        };
    }
    if !text.is_empty() && block.done() && block.kind() != BlockKind::Task {
        text = format!("~~{text}~~");
    }
    if !text.is_empty() && bold {
        text = format!("**{text}**");
    }
    let written = tags::scan(item.text())
        .into_iter()
        .filter(|tag| !presented(tag, block, url.is_some()))
        .filter_map(|tag| item.text().get(tag.span))
        .map(|tag| tag.trim_start_matches(tags::is_whitespace).to_owned());
    let marks = [
        block.starred().then(|| "⭐".to_owned()),
        block.flag().then(|| "🚩".to_owned()),
        block.start().map(|date| format!("🛫 {date}")),
        block.due().map(|date| format!("📅 {date}")),
        block.done_date().map(|date| format!("✅ {date}")),
    ];
    std::iter::once(text)
        .chain(written)
        .chain(marks.into_iter().flatten())
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

/// Whether the tag `tag` of the block `block` is shown other than as written: a date tag whose
/// value is a date, `@done` without a value, `@url` when `linked`, and every other tag the app
/// reads on a block of its type, whose meaning is the app's display (FR-TAG-02).
fn presented(tag: &Tag, block: &Block, linked: bool) -> bool {
    match tag.name.as_str() {
        "start" => block.start().is_some(),
        "due" => block.due().is_some(),
        "done" => tag.value.is_none() || block.done_date().is_some(),
        "url" => linked,
        name => blocks::supported(name, block.kind()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::document::format::parse;

    /// The Markdown of the blocks of `text` whose lines, as written, are `tops`, with both
    /// kinds of attachment shown.
    #[track_caller]
    fn exported(text: &str, tops: &[&str]) -> String {
        exported_showing(text, tops, &Attachment::ALL)
    }

    #[track_caller]
    fn exported_showing(text: &str, tops: &[&str], shown: &[Attachment]) -> String {
        let document = parse(text);
        let ids: Vec<ItemId> = tops
            .iter()
            .map(|top| {
                document
                    .descendants(document.root())
                    .map(|(id, _)| id)
                    .find(|&id| document.get(id).unwrap().text().trim() == *top)
                    .unwrap()
            })
            .collect();
        markdown(&document, &ids, shown)
    }

    // FR-OPS-11, D-165, attachments.md §1's example
    #[test]
    fn a_project_becomes_a_heading_with_its_text_tasks_note_and_comments() {
        let text = "PROJECT A:\n\tRegular text\n\tNOTE @hidden\n\t\t# Any markdown text\n\t\tmultiline text\n\t\t\n\t\t```cpp\n\t\t\u{200B}  indented();\n\t\t```\n\tCOMMENTS @hidden\n\t\t[2026-10-08 00:40] Comment 3\n\t\tNo date\n\t- Task 1\n\t\tRegular text\n\t\tNOTE @hidden\n\t\t\tNote for task 1\n\t\t- Subtask 1 @done\n\t\t- Subtask 2\n\t- Task 2";
        assert_eq!(
            exported(text, &["PROJECT A:"]),
            "# PROJECT A\n\
             \n\
             > # Any markdown text\n\
             > multiline text\n\
             >\n\
             > ```cpp\n\
             >   indented();\n\
             > ```\n\
             >\n\
             > **Comments**\n\
             > - *2026-10-08 00:40* Comment 3\n\
             > - No date\n\
             \n\
             Regular text\n\
             \n\
             - [ ] Task 1\n\
             \x20 > Note for task 1\n\
             \x20 - Regular text\n\
             \x20 - [x] Subtask 1\n\
             \x20 - [ ] Subtask 2\n\
             - [ ] Task 2\n"
        );
    }

    // FR-OPS-11, editing.md §4.1's example
    #[test]
    fn the_example_of_the_spec() {
        let text = "Trip:\n\tNOTE @hidden\n\t\tBook early\n\t- Book flights @done(2026-12-01)\n\t- Pack @due(2027-01-02)\n\t\tCOMMENTS @hidden\n\t\t\t[2026-12-20 09:15] Check the weather\n\t\tPassport";
        assert_eq!(
            exported(text, &["Trip:"]),
            "# Trip\n\n> Book early\n\n- [x] Book flights ✅ 2026-12-01\n- [ ] Pack 📅 2027-01-02\n  > **Comments**\n  > - *2026-12-20 09:15* Check the weather\n  - Passport\n"
        );
    }

    #[test]
    fn nested_projects_and_sections_go_one_level_deeper_down_to_six() {
        let text = "A:\n\tB:\n\t\tSection @section\n\t\t\tC:\n\t\t\t\tD:\n\t\t\t\t\tE:\n\t\t\t\t\t\tF:\n\t\t\t\t\t\t\tG:\n\t\t\t\t\t\t\t\t- t";
        assert_eq!(
            exported(text, &["A:"]),
            "# A\n\n## B\n\n### Section\n\n#### C\n\n##### D\n\n###### E\n\n- **F**\n  - **G**\n    - [ ] t\n"
        );
    }

    #[test]
    fn inside_a_list_projects_are_bold_items_and_text_is_an_item() {
        assert_eq!(
            exported("- t\n\tP:\n\t\tx\n\tSection @section\n\tplain", &["- t"]),
            "- [ ] t\n  - **P**\n    - x\n  - **Section**\n  - plain\n"
        );
    }

    #[test]
    fn a_text_block_is_a_paragraph_with_its_children_as_a_list_after_it() {
        assert_eq!(
            exported("Steps\n\t- a\n\t\t- b\n\tc", &["Steps"]),
            "Steps\n\n- [ ] a\n  - [ ] b\n- c\n"
        );
        assert_eq!(
            exported("@red\n\t- a", &["@red"]),
            "- [ ] a\n",
            "a text block with nothing to show but children gives only its children"
        );
    }

    #[test]
    fn selected_blocks_follow_one_another_and_consecutive_tasks_form_one_list() {
        assert_eq!(
            exported(
                "- a\n- b\nnote\nP:\n- c",
                &["- a", "- b", "note", "P:", "- c"]
            ),
            "- [ ] a\n- [ ] b\n\nnote\n\n# P\n\n- [ ] c\n"
        );
    }

    #[test]
    fn blank_lines_without_content_are_left_out() {
        assert_eq!(exported("- a\n\t\n\t- b", &["- a"]), "- [ ] a\n  - [ ] b\n");
        assert_eq!(exported("P:\n\t\n\tx", &["P:"]), "# P\n\nx\n");
        assert_eq!(exported("a\n\nb", &[""]), "", "only a blank line");
        assert_eq!(
            exported(
                "- a\n\t@red\n\t\tNOTE @hidden\n\t\t\tn\n\t@red\n\t\t- b",
                &["- a"]
            ),
            "- [ ] a\n  -\n    > n\n  -\n    - [ ] b\n",
            "an empty item with a note or children is kept"
        );
    }

    #[test]
    fn dividers_are_rules() {
        assert_eq!(
            exported("---\n---Later---", &["---", "---Later---"]),
            "---\n\n---\n\n**Later**\n"
        );
        assert_eq!(
            exported("- a\n\t---\n\t--- Later ---", &["- a"]),
            "- [ ] a\n  - ---\n  - --- Later ---\n"
        );
    }

    #[test]
    fn done_projects_and_text_are_struck_through_and_done_tasks_checked() {
        assert_eq!(
            exported(
                "P: @done(2026-12-01)\n\tx @done\n\t- t @done(2026-12-02)\n\t\ty @done",
                &["P: @done(2026-12-01)"]
            ),
            "# ~~P~~ ✅ 2026-12-01\n\n~~x~~\n\n- [x] t ✅ 2026-12-02\n  - ~~y~~\n"
        );
        assert_eq!(
            exported("P:\n\tQ: @done\n\t\t- t", &["P:"]),
            "# P\n\n## ~~Q~~\n\n- [ ] t\n"
        );
    }

    #[test]
    fn dates_star_and_flag_follow_the_text_and_other_tags_stay_as_written() {
        assert_eq!(
            exported(
                "- call @context(phone) @due(2027-01-02) @star @flag @start(2026-12-30) @red @bookmark @x",
                &[
                    "- call @context(phone) @due(2027-01-02) @star @flag @start(2026-12-30) @red @bookmark @x"
                ]
            ),
            "- [ ] call @context(phone) @x ⭐ 🚩 🛫 2026-12-30 📅 2027-01-02\n"
        );
        assert_eq!(
            exported(
                "- a @due(someday) @start @done(later) @section",
                &["- a @due(someday) @start @done(later) @section"]
            ),
            "- [x] a @due(someday) @start @done(later) @section\n",
            "a date tag without a date and a tag the type does not read stay as written"
        );
        assert_eq!(
            exported("P: @inbox\n\tx @section @inbox", &["P: @inbox"]),
            "# P\n\n## x @inbox\n",
            "a section is a heading one level deeper, and @inbox is read on a project only"
        );
    }

    #[test]
    fn a_url_tag_makes_the_title_a_link() {
        assert_eq!(
            exported(
                "- docs @url(https://example.com)\n- x @url(nowhere)\n@url(https://example.com/a)",
                &[
                    "- docs @url(https://example.com)",
                    "- x @url(nowhere)",
                    "@url(https://example.com/a)"
                ]
            ),
            "- [ ] [docs](https://example.com)\n- [ ] x @url(nowhere)\n\n<https://example.com/a>\n"
        );
        assert_eq!(
            exported(
                "P: @url(https://e.com) @done",
                &["P: @url(https://e.com) @done"]
            ),
            "# ~~[P](https://e.com)~~\n"
        );
        assert_eq!(
            exported("- t\n\tP: @url(https://e.com)", &["- t"]),
            "- [ ] t\n  - **[P](https://e.com)**\n"
        );
    }

    #[test]
    fn only_the_attachments_turned_on_are_written() {
        let text = "- a\n\tNOTE @hidden\n\t\tn\n\tCOMMENTS @hidden\n\t\t[2026-10-08 00:40] c";
        assert_eq!(
            exported_showing(text, &["- a"], &[Attachment::Comments]),
            "- [ ] a\n  > **Comments**\n  > - *2026-10-08 00:40* c\n"
        );
        assert_eq!(
            exported_showing(text, &["- a"], &[Attachment::Note]),
            "- [ ] a\n  > n\n"
        );
        assert_eq!(exported_showing(text, &["- a"], &[]), "- [ ] a\n");
        assert_eq!(
            exported("- a\n\tOTHER @hidden\n\t\tz", &["- a"]),
            "- [ ] a\n",
            "other special nodes are left out"
        );
    }

    #[test]
    fn nothing_or_lines_that_are_no_blocks_give_no_text() {
        let document = parse("a\nNOTE @hidden");
        let hidden = document.descendants(document.root()).nth(1).unwrap().0;
        assert_eq!(markdown(&document, &[], &Attachment::ALL), "");
        assert_eq!(markdown(&document, &[hidden], &Attachment::ALL), "");
        assert_eq!(
            markdown(&document, &[document.root()], &Attachment::ALL),
            ""
        );
    }
}

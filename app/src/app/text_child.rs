//! `Shift+Enter`: moving the focus between a project, task or section and its first plain text
//! child, added when there is none, as Workflowy moves between a node and its note
//! ([editing.md §3.1](../../../docs/specs/editing.md#31-text-child-d-158), D-158, D-163).

use super::{State, structure::NewBlock};
use crate::document::{Block, BlockKind, blocks, format::Typed};

impl State {
    /// On a project, task or section, focuses its first plain text child, unfolding it, or adds
    /// one as its first child and edits it; on that child, focuses the parent again, taking the
    /// child out when it was added for this and is still empty. Editing goes on on the block it
    /// lands on; anywhere else nothing happens (D-158, D-163).
    pub(super) fn toggle_text_child(&mut self) {
        let Some((block, title)) = self.focused() else {
            return;
        };
        let editing = self.edit.is_some();
        let target = if takes_text_child(&block) {
            self.stop_editing();
            let Some(child) = self.first_text_child(&block) else {
                self.add_block(NewBlock::FirstChild, Some(Typed::Text));
                return;
            };
            // The zoom title shows its children whatever its fold, which the outline above keeps.
            if !title {
                self.folds.remove(block.id());
            }
            child
        } else {
            let Some(parent) = blocks::parent(&self.document, block.id()).filter(|parent| {
                !title
                    && takes_text_child(parent)
                    && self
                        .first_text_child(parent)
                        .is_some_and(|child| child.id() == block.id())
            }) else {
                return;
            };
            if !self.discard_untyped_new_block() {
                self.stop_editing();
            }
            parent
        };
        self.pane.focus = Some(target.id());
        if editing {
            self.start_editing();
        }
    }

    /// The first of `block`'s children the pane shows that is plain text: neither a section nor
    /// a divider, attachments being no blocks.
    fn first_text_child(&self, block: &Block) -> Option<Block> {
        self.shown_children(block)
            .into_iter()
            .find(|child| child.kind() == BlockKind::Text && !child.section() && !child.divider())
    }
}

/// Whether `block` is a project, a task or a section, the blocks whose text child `Shift+Enter`
/// focuses; a divider carrying `@section` has no children (FR-BLK-07).
fn takes_text_child(block: &Block) -> bool {
    matches!(block.kind(), BlockKind::Project | BlockKind::Task)
        || block.section() && !block.divider()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        app::{Location, Message, Mode, SpecialView, TextEdit},
        document::format,
    };

    /// Each line as a tab per depth and its text.
    fn lines(state: &State) -> Vec<String> {
        let document = state.document();
        document
            .descendants(document.root())
            .map(|(id, depth)| {
                format!("{}{}", "\t".repeat(depth), document.get(id).unwrap().text())
            })
            .collect()
    }

    /// `text` with focus moved down `index` rows.
    fn open(text: &str, index: usize) -> State {
        let mut state = State::new(format::parse(text), None);
        for _ in 0..index {
            state.update(Message::FocusNext);
        }
        state
    }

    /// The text of the focused line.
    fn focused(state: &State) -> String {
        let id = state.focus().unwrap();
        state.document().get(id).unwrap().text().to_owned()
    }

    /// The text being edited with `|` at the caret, if any.
    fn shown(state: &State) -> Option<String> {
        let editor = state.editor()?;
        let mut text = editor.text.to_owned();
        text.insert(editor.caret, '|');
        Some(text)
    }

    fn toggle(state: &mut State) {
        state.update(Message::ToggleTextChild);
    }

    // D-158, attachments.md §1
    #[test]
    fn goes_to_the_first_plain_text_child_and_back_without_editing() {
        let outline =
            "- t\n\tNOTE @hidden\n\t\tnote\n\t- sub\n\tS @section\n\t---\n\tfirst\n\tsecond";
        let mut state = open(outline, 0);
        toggle(&mut state);
        assert_eq!(focused(&state), "first");
        assert_eq!(state.mode(), Mode::Navigate);
        toggle(&mut state);
        assert_eq!(focused(&state), "- t");
        assert_eq!(state.mode(), Mode::Navigate);
        assert_eq!(lines(&state).join("\n"), outline, "nothing changed");
    }

    // D-158
    #[test]
    fn does_nothing_on_other_text_blocks() {
        let outline = "- t\n\tfirst\n\tsecond\n\t\tdeep\nP:\n\t--- @section\nloose\n\tunder text";
        for index in [2, 3, 5, 6, 7] {
            let mut state = open(outline, index);
            let before = focused(&state);
            toggle(&mut state);
            assert_eq!(focused(&state), before, "row {index}");
            assert_eq!(lines(&state).join("\n"), outline, "row {index}");
        }
    }

    // D-163, FR-BLK-04
    #[test]
    fn a_section_takes_a_text_child_too() {
        let mut state = open("S @section\n\t- a\n\tnote\n- t\n\tT @section", 0);
        toggle(&mut state);
        assert_eq!(focused(&state), "note");
        toggle(&mut state);
        assert_eq!(focused(&state), "S @section");
        state.update(Message::FocusLast);
        assert_eq!(focused(&state), "T @section");
        toggle(&mut state);
        assert_eq!(
            lines(&state),
            [
                "S @section",
                "\t- a",
                "\tnote",
                "- t",
                "\tT @section",
                "\t\t"
            ],
            "the section's child, not the task's"
        );
        toggle(&mut state);
        assert_eq!(focused(&state), "T @section");
        assert_eq!(lines(&state).len(), 5, "the empty child went");
    }

    // D-158
    #[test]
    fn unfolds_a_collapsed_parent() {
        let mut state = open("P:\n\tnote\n\t- a", 0);
        state.update(Message::Collapse);
        assert_eq!(state.rows().len(), 1);
        toggle(&mut state);
        assert_eq!(focused(&state), "note");
        assert_eq!(state.rows().len(), 3);
    }

    // D-158
    #[test]
    fn editing_goes_on_with_the_caret_at_the_end() {
        let mut state = open("P:\n\tnote\n\t- a", 0);
        state.update(Message::EditAtEnd);
        state.update(Message::Text(TextEdit::Insert('Q')));
        toggle(&mut state);
        assert_eq!(shown(&state).as_deref(), Some("note|"));
        toggle(&mut state);
        assert_eq!(shown(&state).as_deref(), Some("PQ|:"));
        state.update(Message::StopEditing);
        assert_eq!(lines(&state), ["PQ:", "\tnote", "\t- a"]);
        state.update(Message::Undo);
        assert_eq!(
            lines(&state),
            ["P:", "\tnote", "\t- a"],
            "the typing was a step"
        );
    }

    // D-158, editing.md §3
    #[test]
    fn adds_a_first_child_to_type_into_when_there_is_none() {
        let mut state = open("- t\n\tS @section\n\t- a", 0);
        state.update(Message::Collapse);
        toggle(&mut state);
        assert_eq!(lines(&state), ["- t", "\t", "\tS @section", "\t- a"]);
        assert_eq!(shown(&state).as_deref(), Some("|"));
        for c in "hi".chars() {
            state.update(Message::Text(TextEdit::Insert(c)));
        }
        toggle(&mut state);
        assert_eq!(shown(&state).as_deref(), Some("t|"), "editing goes on");
        assert_eq!(lines(&state), ["- t", "\thi", "\tS @section", "\t- a"]);
        state.update(Message::StopEditing);
        state.update(Message::Undo);
        assert_eq!(lines(&state), ["- t", "\tS @section", "\t- a"]);
    }

    // D-158
    #[test]
    fn an_added_child_left_empty_goes_without_a_trace() {
        let mut state = open("- t\n- u", 0);
        state.update(Message::EditAtEnd);
        state.update(Message::Text(TextEdit::Insert('z')));
        toggle(&mut state);
        assert_eq!(lines(&state), ["- tz", "\t", "- u"]);
        toggle(&mut state);
        assert_eq!(lines(&state), ["- tz", "- u"]);
        assert_eq!(shown(&state).as_deref(), Some("tz|"));
        state.update(Message::StopEditing);
        state.update(Message::Undo);
        assert_eq!(lines(&state), ["- t", "- u"], "the only step is the typing");
    }

    // D-158
    #[test]
    fn an_empty_child_that_was_there_stays() {
        let mut state = open("- t\n\tx", 1);
        state.update(Message::EditAtEnd);
        state.update(Message::Text(TextEdit::DeleteWordBackward));
        toggle(&mut state);
        assert_eq!(lines(&state), ["- t", "\t"]);
        assert_eq!(shown(&state).as_deref(), Some("t|"));
    }

    // D-158, FR-NAV-03
    #[test]
    fn works_from_the_zoom_title_but_not_back_out_of_the_zoom() {
        let mut state = open("P:\n\t- a\n\tnote\n\t\tdeep", 0);
        state.update(Message::ZoomIn);
        state.update(Message::FocusFirst);
        toggle(&mut state);
        assert_eq!(focused(&state), "note");
        toggle(&mut state);
        assert_eq!(focused(&state), "P:", "the title");
        state.update(Message::FocusLast);
        state.update(Message::FocusParent);
        state.update(Message::ZoomIn);
        state.update(Message::FocusFirst);
        toggle(&mut state);
        assert_eq!(focused(&state), "note", "a text title stays");
        assert_eq!(state.mode(), Mode::Navigate);
    }

    // D-158
    #[test]
    fn does_nothing_in_an_empty_outline() {
        let mut state = open("", 0);
        toggle(&mut state);
        assert!(state.rows().is_empty());
        assert_eq!(state.mode(), Mode::Navigate);
    }

    // D-158, FR-NAV-03
    #[test]
    fn leaves_the_zoom_blocks_fold_alone() {
        let mut state = open("P:\n\tnote\nQ:", 0);
        state.update(Message::Collapse);
        state.update(Message::ZoomIn);
        state.update(Message::FocusFirst);
        toggle(&mut state);
        assert_eq!(focused(&state), "note");
        state.update(Message::ZoomOut);
        assert_eq!(state.rows().len(), 2, "P stays collapsed");
    }

    // D-158, navigation.md §7
    #[test]
    fn does_nothing_in_a_special_view() {
        let mut state = open("- t @star", 0);
        state.update(Message::GoTo(Location::View(SpecialView::Starred)));
        toggle(&mut state);
        assert_eq!(lines(&state), ["- t @star"]);
        assert_eq!(state.mode(), Mode::Navigate);
    }
}

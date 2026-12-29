//! The registry's tables: every command with the mode it belongs to and its default bindings
//! ([keybindings.md §2–3](../../../../docs/specs/keybindings.md#2-navigate-mode)), the keys of
//! the open Navigator (§4), and the commands of each mode the shortcuts panel lists, grouped
//! (FR-KEY-04).

use super::{Animations, Command};
use crate::{
    app::{
        CopyAs, Mode, NavigatorInput, NewBlock, PaneChange, Paste, SelectionChange, SpecialView,
    },
    document::{DateChange, DateTag, Flag, TagColor, format::Typed, inline::Marker},
};

/// A command in one mode with its default bindings.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Entry {
    /// The command.
    pub command: Command,
    /// The mode it is given in.
    pub mode: Mode,
    /// Its keys, each written as in the config file: `mod+mod+key` in lower case for a key with
    /// `ctrl`, `alt` or `shift`, the character itself for a key without them, or several keys
    /// separated by spaces for a sequence ([keybindings.md §5]). A command can have none.
    ///
    /// [keybindings.md §5]: ../../../../docs/specs/keybindings.md#5-configuration
    pub keys: &'static [&'static str],
}

/// An [`Entry`] of a command, a mode and keys.
macro_rules! entry {
    ($command:expr, $mode:expr, $keys:expr $(,)?) => {
        Entry {
            command: $command,
            mode: $mode,
            keys: $keys,
        }
    };
}

/// Every command in every mode it belongs to, in the order of [keybindings.md] within each
/// mode. Edit mode's standard text keys (caret motion, selection and deletion) are the text
/// field's, not commands.
///
/// [keybindings.md]: ../../../../docs/specs/keybindings.md
pub const REGISTRY: &[Entry] = &[
    entry!(Command::Quit, Mode::Navigate, &["ctrl+q"]),
    entry!(Command::FocusNext, Mode::Navigate, &["j", "down"]),
    entry!(Command::FocusPrevious, Mode::Navigate, &["k", "up"]),
    entry!(Command::Collapse, Mode::Navigate, &["h", "left"]),
    entry!(Command::Expand, Mode::Navigate, &["l", "right"]),
    entry!(
        Command::FocusNextSibling,
        Mode::Navigate,
        &["}", "ctrl+down", "g j"]
    ),
    entry!(
        Command::FocusPreviousSibling,
        Mode::Navigate,
        &["{", "ctrl+up", "g k"]
    ),
    entry!(Command::FocusFirstSibling, Mode::Navigate, &["^"]),
    entry!(Command::FocusLastSibling, Mode::Navigate, &["$"]),
    entry!(Command::FocusParent, Mode::Navigate, &["#"]),
    entry!(Command::FocusLastChild, Mode::Navigate, &[]),
    entry!(Command::FocusFirst, Mode::Navigate, &["g g", "home"]),
    entry!(Command::FocusLast, Mode::Navigate, &["G", "end"]),
    entry!(Command::PageDown, Mode::Navigate, &["ctrl+d", "pagedown"]),
    entry!(Command::PageUp, Mode::Navigate, &["ctrl+u", "pageup"]),
    entry!(Command::ToggleFold, Mode::Navigate, &["'"]),
    entry!(Command::ToggleSubtree, Mode::Navigate, &["\""]),
    entry!(Command::ExpandLevel, Mode::Navigate, &["="]),
    entry!(Command::CollapseLevel, Mode::Navigate, &["-"]),
    entry!(Command::ExpandAll, Mode::Navigate, &["+"]),
    entry!(Command::CollapseAll, Mode::Navigate, &["_"]),
    entry!(Command::ZoomIn, Mode::Navigate, &[".", "g z"]),
    entry!(Command::ZoomOut, Mode::Navigate, &[",", "g u"]),
    entry!(Command::GoHome, Mode::Navigate, &["ctrl+'", "g h"]),
    entry!(
        Command::GoToView(SpecialView::Today),
        Mode::Navigate,
        &["g t", "g T"]
    ),
    entry!(
        Command::GoToView(SpecialView::Upcoming),
        Mode::Navigate,
        &["g U"]
    ),
    entry!(
        Command::GoToView(SpecialView::Overdue),
        Mode::Navigate,
        &["g O"]
    ),
    entry!(
        Command::GoToView(SpecialView::Colors),
        Mode::Navigate,
        &["g C"]
    ),
    entry!(
        Command::GoToView(SpecialView::Logbook),
        Mode::Navigate,
        &["g L"]
    ),
    entry!(
        Command::GoToView(SpecialView::Starred),
        Mode::Navigate,
        &["g S"]
    ),
    entry!(
        Command::GoToView(SpecialView::Flagged),
        Mode::Navigate,
        &["g F"]
    ),
    entry!(
        Command::Navigator(NavigatorInput::GoToInbox),
        Mode::Navigate,
        &["g i"]
    ),
    entry!(Command::Back, Mode::Navigate, &["<", "H", "alt+left"]),
    entry!(Command::Forward, Mode::Navigate, &[">", "L", "alt+right"]),
    entry!(Command::Edit, Mode::Navigate, &["enter"]),
    entry!(
        Command::New(NewBlock::Below, None),
        Mode::Navigate,
        &["o", "space"]
    ),
    entry!(
        Command::New(NewBlock::Below, Some(Typed::Section)),
        Mode::Navigate,
        &[],
    ),
    entry!(
        Command::New(NewBlock::Below, Some(Typed::Project)),
        Mode::Navigate,
        &[],
    ),
    entry!(
        Command::New(NewBlock::Below, Some(Typed::Task)),
        Mode::Navigate,
        &[],
    ),
    entry!(
        Command::New(NewBlock::Below, Some(Typed::Text)),
        Mode::Navigate,
        &[],
    ),
    entry!(Command::New(NewBlock::Above, None), Mode::Navigate, &["O"]),
    entry!(
        Command::New(NewBlock::Above, Some(Typed::Section)),
        Mode::Navigate,
        &[],
    ),
    entry!(
        Command::New(NewBlock::Above, Some(Typed::Project)),
        Mode::Navigate,
        &[],
    ),
    entry!(
        Command::New(NewBlock::Above, Some(Typed::Task)),
        Mode::Navigate,
        &[],
    ),
    entry!(
        Command::New(NewBlock::Above, Some(Typed::Text)),
        Mode::Navigate,
        &[],
    ),
    entry!(
        Command::New(NewBlock::LastChild, None),
        Mode::Navigate,
        &["i"],
    ),
    entry!(
        Command::New(NewBlock::LastChild, Some(Typed::Section)),
        Mode::Navigate,
        &[],
    ),
    entry!(
        Command::New(NewBlock::LastChild, Some(Typed::Project)),
        Mode::Navigate,
        &[],
    ),
    entry!(
        Command::New(NewBlock::LastChild, Some(Typed::Task)),
        Mode::Navigate,
        &[],
    ),
    entry!(
        Command::New(NewBlock::LastChild, Some(Typed::Text)),
        Mode::Navigate,
        &[],
    ),
    entry!(
        Command::New(NewBlock::FirstChild, None),
        Mode::Navigate,
        &["I"],
    ),
    entry!(
        Command::New(NewBlock::FirstChild, Some(Typed::Section)),
        Mode::Navigate,
        &[],
    ),
    entry!(
        Command::New(NewBlock::FirstChild, Some(Typed::Project)),
        Mode::Navigate,
        &[],
    ),
    entry!(
        Command::New(NewBlock::FirstChild, Some(Typed::Task)),
        Mode::Navigate,
        &[],
    ),
    entry!(
        Command::New(NewBlock::FirstChild, Some(Typed::Text)),
        Mode::Navigate,
        &[],
    ),
    entry!(Command::New(NewBlock::End, None), Mode::Navigate, &["a"]),
    entry!(
        Command::New(NewBlock::End, Some(Typed::Section)),
        Mode::Navigate,
        &[],
    ),
    entry!(
        Command::New(NewBlock::End, Some(Typed::Project)),
        Mode::Navigate,
        &[],
    ),
    entry!(
        Command::New(NewBlock::End, Some(Typed::Task)),
        Mode::Navigate,
        &[],
    ),
    entry!(
        Command::New(NewBlock::End, Some(Typed::Text)),
        Mode::Navigate,
        &[],
    ),
    entry!(Command::New(NewBlock::Start, None), Mode::Navigate, &["A"]),
    entry!(
        Command::New(NewBlock::Start, Some(Typed::Section)),
        Mode::Navigate,
        &[],
    ),
    entry!(
        Command::New(NewBlock::Start, Some(Typed::Project)),
        Mode::Navigate,
        &[],
    ),
    entry!(
        Command::New(NewBlock::Start, Some(Typed::Task)),
        Mode::Navigate,
        &[],
    ),
    entry!(
        Command::New(NewBlock::Start, Some(Typed::Text)),
        Mode::Navigate,
        &[],
    ),
    entry!(
        Command::ToggleTextChild,
        Mode::Navigate,
        &["shift+enter", "n"],
    ),
    entry!(Command::QuickAdd, Mode::Navigate, &["q"]),
    entry!(Command::SelectInbox, Mode::Navigate, &[]),
    entry!(Command::ResetInbox, Mode::Navigate, &[]),
    entry!(
        Command::Select(SelectionChange::ExtendDown),
        Mode::Navigate,
        &["shift+down"],
    ),
    entry!(
        Command::Select(SelectionChange::ExtendUp),
        Mode::Navigate,
        &["shift+up"],
    ),
    entry!(
        Command::Select(SelectionChange::Toggle),
        Mode::Navigate,
        &["v"],
    ),
    entry!(
        Command::Select(SelectionChange::Visual),
        Mode::Navigate,
        &["V"],
    ),
    entry!(
        Command::Select(SelectionChange::All),
        Mode::Navigate,
        &["ctrl+a"],
    ),
    entry!(
        Command::Select(SelectionChange::Clear),
        Mode::Navigate,
        &["esc"],
    ),
    entry!(Command::Indent, Mode::Navigate, &["]"]),
    entry!(Command::Outdent, Mode::Navigate, &["["]),
    entry!(Command::MoveUp, Mode::Navigate, &["K", "alt+k", "alt+up"]),
    entry!(
        Command::MoveDown,
        Mode::Navigate,
        &["J", "alt+j", "alt+down"]
    ),
    entry!(Command::Group, Mode::Navigate, &[]),
    entry!(Command::MoveTo, Mode::Navigate, &["M", "g m"]),
    entry!(Command::Delete, Mode::Navigate, &["delete"]),
    entry!(Command::Duplicate, Mode::Navigate, &["D"]),
    entry!(
        Command::Copy(CopyAs::TaskPaper),
        Mode::Navigate,
        &["y", "ctrl+c"]
    ),
    entry!(Command::Copy(CopyAs::Markdown), Mode::Navigate, &[]),
    entry!(Command::Cut, Mode::Navigate, &["d d", "ctrl+x"]),
    entry!(
        Command::Paste(Paste::Below),
        Mode::Navigate,
        &["p", "ctrl+v"],
    ),
    entry!(
        Command::Paste(Paste::Above),
        Mode::Navigate,
        &["P", "alt+v"],
    ),
    entry!(Command::Undo, Mode::Navigate, &["z", "u", "ctrl+z"]),
    entry!(Command::Redo, Mode::Navigate, &["Z", "ctrl+y", "ctrl+r"]),
    entry!(Command::ToggleDone, Mode::Navigate, &["x"]),
    entry!(
        Command::ChangeDate(DateTag::Start, DateChange::Today),
        Mode::Navigate,
        &["t"],
    ),
    entry!(
        Command::ChangeDate(DateTag::Start, DateChange::Tomorrow),
        Mode::Navigate,
        &["w"],
    ),
    entry!(
        Command::ChangeDate(DateTag::Due, DateChange::Today),
        Mode::Navigate,
        &["T"],
    ),
    entry!(
        Command::ChangeDate(DateTag::Due, DateChange::Tomorrow),
        Mode::Navigate,
        &["W"],
    ),
    entry!(
        Command::ChangeDate(DateTag::Start, DateChange::Earlier),
        Mode::Navigate,
        &["ctrl+[", "m ["],
    ),
    entry!(
        Command::ChangeDate(DateTag::Start, DateChange::Later),
        Mode::Navigate,
        &["ctrl+]", "m ]"],
    ),
    entry!(
        Command::ChangeDate(DateTag::Due, DateChange::Earlier),
        Mode::Navigate,
        &["ctrl+{", "m {"],
    ),
    entry!(
        Command::ChangeDate(DateTag::Due, DateChange::Later),
        Mode::Navigate,
        &["ctrl+}", "m }"],
    ),
    entry!(
        Command::OpenDatePrompt(DateTag::Start),
        Mode::Navigate,
        &["m s"],
    ),
    entry!(
        Command::OpenDatePrompt(DateTag::Due),
        Mode::Navigate,
        &["m d"],
    ),
    entry!(Command::ClearDate(DateTag::Start), Mode::Navigate, &[]),
    entry!(Command::ClearDate(DateTag::Due), Mode::Navigate, &[]),
    entry!(Command::SetColor(Some(TagColor::Red)), Mode::Navigate, &[]),
    entry!(
        Command::SetColor(Some(TagColor::Yellow)),
        Mode::Navigate,
        &[]
    ),
    entry!(
        Command::SetColor(Some(TagColor::Green)),
        Mode::Navigate,
        &[]
    ),
    entry!(Command::SetColor(Some(TagColor::Blue)), Mode::Navigate, &[]),
    entry!(Command::SetColor(None), Mode::Navigate, &["C"]),
    entry!(Command::CycleColor, Mode::Navigate, &[]),
    entry!(Command::OpenColorPicker, Mode::Navigate, &["m c"]),
    entry!(Command::ToggleFlag(Flag::Star), Mode::Navigate, &["s"]),
    entry!(Command::ToggleFlag(Flag::Bookmark), Mode::Navigate, &["b"],),
    entry!(Command::ToggleFlag(Flag::Flagged), Mode::Navigate, &["!"],),
    entry!(Command::CycleType, Mode::Navigate, &["ctrl+t"]),
    entry!(Command::OpenTypePicker, Mode::Navigate, &["m y"]),
    entry!(Command::ToggleSection, Mode::Navigate, &["S"]),
    entry!(Command::SetSection(true), Mode::Navigate, &[]),
    entry!(Command::SetSection(false), Mode::Navigate, &[]),
    entry!(Command::EditNode, Mode::Navigate, &["e"]),
    entry!(Command::OpenAttachments, Mode::Navigate, &["\\", "&"]),
    entry!(Command::QuickComment, Mode::Navigate, &["c"]),
    entry!(Command::OpenUrl, Mode::Navigate, &["g x"]),
    entry!(Command::ToggleShowDone, Mode::Navigate, &["ctrl+o", "g c"]),
    entry!(Command::ToggleWrap, Mode::Navigate, &["alt+z", "g w"]),
    entry!(Command::ChooseTheme, Mode::Navigate, &[]),
    entry!(Command::OpenSettings, Mode::Navigate, &["g ,"]),
    entry!(
        Command::SetAnimations(Animations::Full),
        Mode::Navigate,
        &[]
    ),
    entry!(
        Command::SetAnimations(Animations::Reduced),
        Mode::Navigate,
        &[]
    ),
    entry!(Command::SetAnimations(Animations::Off), Mode::Navigate, &[]),
    entry!(Command::StartWeather, Mode::Navigate, &[]),
    entry!(Command::GoToSymbol, Mode::Navigate, &["g s", "/"]),
    entry!(Command::GoToProject, Mode::Navigate, &["g P"]),
    entry!(Command::ToggleShortcuts, Mode::Navigate, &["?"]),
    entry!(Command::ScrollShortcutsDown, Mode::Navigate, &[")"]),
    entry!(Command::ScrollShortcutsUp, Mode::Navigate, &["("]),
    entry!(Command::ShowKeymap, Mode::Navigate, &["g ?", "f1"]),
    entry!(Command::ToggleNavigator, Mode::Navigate, &["ctrl+k", "|"]),
    entry!(Command::GoToCommand, Mode::Navigate, &["ctrl+p", ":"]),
    entry!(Command::Count, Mode::Navigate, &[]),
    entry!(Command::SaveAs, Mode::Navigate, &[]),
    entry!(
        Command::ContextMenu,
        Mode::Navigate,
        &["ctrl+m", "ctrl+|", "R", "shift+f10", "menu"],
    ),
    entry!(
        Command::Pane(PaneChange::Open),
        Mode::Navigate,
        &["ctrl+\\", "ctrl+w v"],
    ),
    entry!(
        Command::Pane(PaneChange::OpenLocation),
        Mode::Navigate,
        &["ctrl+w s"],
    ),
    entry!(
        Command::Pane(PaneChange::Focus(0)),
        Mode::Navigate,
        &["alt+1", "g 1"],
    ),
    entry!(
        Command::Pane(PaneChange::Focus(1)),
        Mode::Navigate,
        &["alt+2", "g 2"],
    ),
    entry!(
        Command::Pane(PaneChange::Focus(2)),
        Mode::Navigate,
        &["alt+3", "g 3"],
    ),
    entry!(
        Command::Pane(PaneChange::Focus(3)),
        Mode::Navigate,
        &["alt+4", "g 4"],
    ),
    entry!(
        Command::Pane(PaneChange::Focus(4)),
        Mode::Navigate,
        &["alt+5", "g 5"],
    ),
    entry!(
        Command::Pane(PaneChange::Focus(5)),
        Mode::Navigate,
        &["alt+6", "g 6"],
    ),
    entry!(
        Command::Pane(PaneChange::Focus(6)),
        Mode::Navigate,
        &["alt+7", "g 7"],
    ),
    entry!(
        Command::Pane(PaneChange::Focus(7)),
        Mode::Navigate,
        &["alt+8", "g 8"],
    ),
    entry!(
        Command::Pane(PaneChange::Focus(8)),
        Mode::Navigate,
        &["alt+9", "g 9"],
    ),
    entry!(
        Command::Pane(PaneChange::FocusLeft),
        Mode::Navigate,
        &[
            "shift+tab",
            "ctrl+shift+left",
            "ctrl+,",
            "ctrl+w left",
            "ctrl+w h",
            "ctrl+w W",
            "g p"
        ],
    ),
    entry!(
        Command::Pane(PaneChange::FocusRight),
        Mode::Navigate,
        &[
            "tab",
            "ctrl+shift+right",
            "ctrl+.",
            "ctrl+w right",
            "ctrl+w l",
            "ctrl+w w",
            "g n"
        ],
    ),
    entry!(
        Command::Pane(PaneChange::MoveLeft),
        Mode::Navigate,
        &["ctrl+w H"]
    ),
    entry!(
        Command::Pane(PaneChange::MoveRight),
        Mode::Navigate,
        &["ctrl+w L"]
    ),
    entry!(
        Command::Pane(PaneChange::Close),
        Mode::Navigate,
        &["ctrl+w c", "ctrl+w q"]
    ),
    entry!(
        Command::NarrowPane,
        Mode::Navigate,
        &["ctrl+w <", "alt+shift+h"],
    ),
    entry!(
        Command::WidenPane,
        Mode::Navigate,
        &["ctrl+w >", "alt+shift+l"],
    ),
    entry!(Command::Quit, Mode::Edit, &["ctrl+q"]),
    entry!(Command::StopEditing, Mode::Edit, &["enter", "esc"]),
    entry!(Command::NewNext, Mode::Edit, &["ctrl+enter", "alt+enter"]),
    entry!(
        Command::ToggleTextChild,
        Mode::Edit,
        &["shift+enter", "ctrl+n"]
    ),
    entry!(Command::EditAdjacent(false), Mode::Edit, &["up"]),
    entry!(Command::EditAdjacent(true), Mode::Edit, &["down"]),
    entry!(Command::OpenCommandMenu, Mode::Edit, &["/"]),
    entry!(Command::CycleType, Mode::Edit, &["ctrl+t"]),
    entry!(Command::Retype(Typed::Project), Mode::Edit, &[]),
    entry!(Command::Retype(Typed::Task), Mode::Edit, &[]),
    entry!(Command::Retype(Typed::Text), Mode::Edit, &[]),
    entry!(Command::Retype(Typed::Section), Mode::Edit, &[]),
    entry!(Command::Indent, Mode::Edit, &["tab"]),
    entry!(Command::Outdent, Mode::Edit, &["shift+tab"]),
    entry!(Command::ToggleMarker(Marker::Bold), Mode::Edit, &["ctrl+b"]),
    entry!(
        Command::ToggleMarker(Marker::Code),
        Mode::Edit,
        &["alt+`", "ctrl+g"],
    ),
    entry!(Command::Undo, Mode::Edit, &["ctrl+z"]),
    entry!(Command::Redo, Mode::Edit, &["ctrl+y"]),
    entry!(Command::Copy(CopyAs::TaskPaper), Mode::Edit, &["ctrl+c"]),
    entry!(Command::Cut, Mode::Edit, &["ctrl+x"]),
    entry!(Command::Paste(Paste::Below), Mode::Edit, &["ctrl+v"]),
];

/// The keys of the open Navigator, each command's written as in [`Entry::keys`]; other keys do
/// nothing there ([keybindings.md §4]).
///
/// [keybindings.md §4]: ../../../../docs/specs/keybindings.md#4-other-contexts
pub const NAVIGATOR: &[(Command, &[&str])] = &[
    (
        Command::Navigator(NavigatorInput::Next),
        &["down", "ctrl+n"],
    ),
    (
        Command::Navigator(NavigatorInput::Previous),
        &["up", "ctrl+p"],
    ),
    (Command::Navigator(NavigatorInput::Collapse), &["left"]),
    (Command::Navigator(NavigatorInput::Expand), &["right"]),
    (Command::Navigator(NavigatorInput::Choose), &["enter"]),
    (
        Command::Pane(PaneChange::Open),
        &["ctrl+\\", "alt+enter", "ctrl+v", "ctrl+t"],
    ),
    (Command::Navigator(NavigatorInput::Erase), &["backspace"]),
    (Command::Navigator(NavigatorInput::Leave), &["esc"]),
    (
        Command::ContextMenu,
        &["ctrl+m", "ctrl+|", "ctrl+r", "shift+f10", "menu"],
    ),
    (Command::ToggleNavigator, &["ctrl+k", "|"]),
    (Command::Quit, &["ctrl+q"]),
];

/// A group of bindings as [keybindings.md] groups them, which the shortcuts panel lists the
/// commands under.
///
/// [keybindings.md]: ../../../../docs/specs/keybindings.md
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Group {
    /// Moving the focus.
    Moving,
    /// Folding blocks.
    Folding,
    /// Zooming and the zoom history.
    Zoom,
    /// Editing and creating blocks in navigate mode.
    Creating,
    /// Selecting blocks.
    Selection,
    /// Changing the outline's structure, the clipboard and undo.
    Structure,
    /// A block's dates, tags, color and type.
    Metadata,
    /// The view, panels and quitting.
    View,
    /// Edit mode's own commands.
    Editing,
    /// The keys of the open Navigator.
    Navigator,
    /// The keys of an open picker or palette.
    Picker,
    /// The keys of the open date prompt.
    DatePrompt,
    /// The keys of the open Quick Add panel.
    QuickAdd,
    /// The keys of the open Quick Comment prompt.
    QuickComment,
    /// The keys of the open Edit Node dialog.
    NodeEditor,
}

impl Group {
    /// The group's name, which heads its commands in the shortcuts panel.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Moving => "Moving",
            Self::Folding => "Folding",
            Self::Zoom => "Zoom and History",
            Self::Creating => "Editing and Creating",
            Self::Selection => "Selection",
            Self::Structure => "Structure",
            Self::Metadata => "Block Metadata",
            Self::View => "View and Panels",
            Self::Editing => "Editing",
            Self::Navigator => "Navigator",
            Self::Picker => "Pickers and Palettes",
            Self::DatePrompt => "Date Prompt",
            Self::QuickAdd => "Quick Add",
            Self::QuickComment => "Quick Comment",
            Self::NodeEditor => "Edit Node",
        }
    }
}

/// The most useful commands of each mode, which the shortcuts panel lists, grouped and in the
/// order of [keybindings.md] (FR-KEY-04, [ui.md §4]). Every one is bound in its mode.
///
/// [keybindings.md]: ../../../../docs/specs/keybindings.md
/// [ui.md §4]: ../../../../docs/specs/ui.md#4-shortcuts-panel-fr-key-04
const SHORTCUTS: &[(Mode, Group, &[Command])] = &[
    (
        Mode::Navigate,
        Group::Moving,
        &[
            Command::FocusNext,
            Command::FocusPrevious,
            Command::Collapse,
            Command::Expand,
            Command::FocusFirst,
            Command::FocusLast,
        ],
    ),
    (
        Mode::Navigate,
        Group::Folding,
        &[
            Command::ToggleFold,
            Command::ExpandAll,
            Command::CollapseAll,
        ],
    ),
    (
        Mode::Navigate,
        Group::Zoom,
        &[
            Command::ZoomIn,
            Command::ZoomOut,
            Command::GoHome,
            Command::Back,
            Command::Forward,
            Command::GoToView(SpecialView::Today),
            Command::GoToView(SpecialView::Upcoming),
            Command::GoToView(SpecialView::Overdue),
            Command::GoToView(SpecialView::Colors),
            Command::GoToView(SpecialView::Logbook),
            Command::GoToView(SpecialView::Starred),
            Command::GoToView(SpecialView::Flagged),
            Command::Navigator(NavigatorInput::GoToInbox),
        ],
    ),
    (
        Mode::Navigate,
        Group::Creating,
        &[
            Command::Edit,
            Command::New(NewBlock::Below, None),
            Command::New(NewBlock::LastChild, None),
            Command::ToggleTextChild,
            Command::QuickAdd,
        ],
    ),
    (
        Mode::Navigate,
        Group::Selection,
        &[
            Command::Select(SelectionChange::ExtendDown),
            Command::Select(SelectionChange::Toggle),
            Command::Select(SelectionChange::Visual),
        ],
    ),
    (
        Mode::Navigate,
        Group::Structure,
        &[
            Command::Indent,
            Command::Outdent,
            Command::MoveUp,
            Command::MoveDown,
            Command::Cut,
            Command::Copy(CopyAs::TaskPaper),
            Command::Paste(Paste::Below),
            Command::Undo,
            Command::Redo,
        ],
    ),
    (
        Mode::Navigate,
        Group::Metadata,
        &[
            Command::ToggleDone,
            Command::ChangeDate(DateTag::Start, DateChange::Today),
            Command::ChangeDate(DateTag::Due, DateChange::Today),
            Command::OpenDatePrompt(DateTag::Due),
            Command::OpenColorPicker,
            Command::ToggleFlag(Flag::Bookmark),
            Command::EditNode,
            Command::OpenAttachments,
            Command::QuickComment,
        ],
    ),
    (
        Mode::Navigate,
        Group::View,
        &[
            Command::ToggleShowDone,
            Command::ToggleWrap,
            Command::ToggleNavigator,
            Command::GoToSymbol,
            Command::GoToProject,
            Command::GoToCommand,
            Command::ShowKeymap,
            Command::OpenSettings,
            Command::ContextMenu,
            Command::Pane(PaneChange::Open),
            Command::Pane(PaneChange::Close),
            Command::Quit,
        ],
    ),
    (
        Mode::Edit,
        Group::Editing,
        &[
            Command::StopEditing,
            Command::NewNext,
            Command::ToggleTextChild,
            Command::EditAdjacent(false),
            Command::EditAdjacent(true),
            Command::OpenCommandMenu,
            Command::CycleType,
            Command::ToggleMarker(Marker::Bold),
            Command::ToggleMarker(Marker::Code),
        ],
    ),
    (
        Mode::Edit,
        Group::Structure,
        &[
            Command::Indent,
            Command::Outdent,
            Command::Undo,
            Command::Redo,
            Command::Copy(CopyAs::TaskPaper),
            Command::Paste(Paste::Below),
        ],
    ),
    (Mode::Edit, Group::View, &[Command::Quit]),
];

/// What the Keymap dialog lists of `mode` (D-140): every command of the mode in the registry,
/// bound or not, under the groups of the shortcuts panel, in their order. A command the panel
/// lists is in its group; any other is in the group of the command before it in the registry,
/// which keeps the order of [keybindings.md], as the site's cheat sheet groups them.
///
/// [keybindings.md]: ../../../../docs/specs/keybindings.md
#[must_use]
pub fn keymap(mode: Mode) -> Vec<(Group, Vec<&'static Entry>)> {
    let mut groups: Vec<(Group, Vec<&'static Entry>)> = SHORTCUTS
        .iter()
        .filter(|(listed, ..)| *listed == mode)
        .map(|&(_, group, _)| (group, Vec::new()))
        .collect();
    let mut current = None;
    for entry in REGISTRY.iter().filter(|entry| entry.mode == mode) {
        let listed = SHORTCUTS
            .iter()
            .find(|(listed, _, commands)| *listed == mode && commands.contains(&entry.command));
        current = listed.map(|&(_, group, _)| group).or(current);
        if let Some((_, entries)) = groups.iter_mut().find(|(group, _)| Some(*group) == current) {
            entries.push(entry);
        }
    }
    groups
}

/// What the shortcuts panel lists in `mode`: each group with the registry entries of its
/// commands, which hold their keys (FR-KEY-04).
#[must_use]
pub fn shortcuts(mode: Mode) -> Vec<(Group, Vec<&'static Entry>)> {
    SHORTCUTS
        .iter()
        .filter(|(listed, ..)| *listed == mode)
        .map(|&(_, group, commands)| {
            let entries = commands
                .iter()
                .filter_map(|&command| {
                    REGISTRY
                        .iter()
                        .find(|entry| entry.command == command && entry.mode == mode)
                })
                .collect();
            (group, entries)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;

    #[test]
    fn each_command_appears_once_in_each_of_its_modes() {
        let mut seen = HashSet::new();
        for entry in REGISTRY {
            assert!(
                seen.insert(format!("{:?} {:?}", entry.command, entry.mode)),
                "{entry:?}"
            );
        }
    }

    #[test]
    fn no_key_is_bound_twice_in_a_mode() {
        let mut seen = HashSet::new();
        for entry in REGISTRY {
            for keys in entry.keys {
                assert!(
                    seen.insert(format!("{keys} {:?}", entry.mode)),
                    "{keys} in {:?}",
                    entry.mode
                );
            }
        }
    }

    // FR-KEY-04
    #[test]
    fn the_shortcuts_panel_lists_bound_commands_of_its_mode_once() {
        for (mode, _, commands) in SHORTCUTS {
            for command in *commands {
                assert!(
                    REGISTRY.iter().any(|entry| entry.command == *command
                        && entry.mode == *mode
                        && !entry.keys.is_empty()),
                    "{command:?} is not bound in {mode:?}"
                );
            }
        }
        for mode in [Mode::Navigate, Mode::Edit] {
            let listed: Vec<_> = shortcuts(mode)
                .into_iter()
                .flat_map(|(_, entries)| entries)
                .collect();
            let distinct: HashSet<_> = listed.iter().map(|entry| entry.command.name()).collect();
            assert_eq!(distinct.len(), listed.len(), "{mode:?}");
            assert!(listed.iter().all(|entry| entry.mode == mode), "{mode:?}");
        }
    }

    // FR-KEY-04
    #[test]
    fn the_shortcuts_panel_groups_each_modes_commands_in_the_order_of_the_key_bindings() {
        let groups = |mode| -> Vec<_> {
            shortcuts(mode)
                .into_iter()
                .map(|(group, entries)| (group.name(), entries.len()))
                .collect()
        };
        assert_eq!(
            groups(Mode::Navigate),
            [
                ("Moving", 6),
                ("Folding", 3),
                ("Zoom and History", 13),
                ("Editing and Creating", 5),
                ("Selection", 3),
                ("Structure", 9),
                ("Block Metadata", 9),
                ("View and Panels", 12),
            ]
        );
        assert_eq!(
            groups(Mode::Edit),
            [("Editing", 9), ("Structure", 6), ("View and Panels", 1)]
        );
        let edit = shortcuts(Mode::Edit);
        let (_, editing) = &edit[0];
        assert_eq!(editing[0].keys, ["enter", "esc"], "edit mode's own keys");
        let (_, zoom) = &shortcuts(Mode::Navigate)[2];
        assert_eq!(zoom[2].keys, ["ctrl+'", "g h"], "Go Home");
        let (_, view) = &shortcuts(Mode::Navigate)[7];
        assert_eq!(view[2].keys, ["ctrl+k", "|"], "Open Navigator");
        assert_eq!(view[6].keys, ["g ?", "f1"], "Keymap");
        assert_eq!(view[11].keys, ["ctrl+q"]);
    }

    // FR-KEY-07, D-140
    #[test]
    fn the_keymap_lists_every_command_of_a_mode_once_in_the_groups_of_the_shortcuts_panel() {
        for mode in [Mode::Navigate, Mode::Edit] {
            let groups = keymap(mode);
            let order = |groups: Vec<(Group, Vec<&Entry>)>| -> Vec<Group> {
                groups.into_iter().map(|(group, _)| group).collect()
            };
            assert_eq!(order(keymap(mode)), order(shortcuts(mode)), "{mode:?}");
            let listed: Vec<_> = groups.iter().flat_map(|(_, entries)| entries).collect();
            let registered: Vec<_> = REGISTRY.iter().filter(|entry| entry.mode == mode).collect();
            assert_eq!(listed.len(), registered.len(), "{mode:?}");
            assert!(
                registered.iter().all(|entry| listed.contains(&entry)),
                "{mode:?}"
            );
            for (group, entries) in shortcuts(mode) {
                let (_, all) = groups.iter().find(|(of, _)| *of == group).unwrap();
                assert!(
                    entries.iter().all(|entry| all.contains(entry)),
                    "{group:?} keeps the panel's commands"
                );
            }
        }
    }

    // FR-KEY-07, D-140
    #[test]
    fn the_keymap_puts_a_command_the_panel_leaves_out_in_the_group_of_the_one_before_it() {
        let names = |mode, at: usize| -> (&str, Vec<String>) {
            let (group, entries) = &keymap(mode)[at];
            (
                group.name(),
                entries
                    .iter()
                    .map(|entry| entry.command.name().into_owned())
                    .collect(),
            )
        };
        let (group, moving) = names(Mode::Navigate, 0);
        assert_eq!(group, "Moving");
        assert_eq!(
            moving[..6],
            [
                "Next Block",
                "Previous Block",
                "Collapse",
                "Expand",
                "Next Sibling",
                "Previous Sibling"
            ],
            "in the order of the registry"
        );
        assert!(
            !moving.contains(&"Quit".to_owned()),
            "Quit is in its own group"
        );
        let (group, folding) = names(Mode::Navigate, 1);
        assert_eq!(group, "Folding");
        assert_eq!(
            folding,
            [
                "Toggle Fold",
                "Toggle Subtree Fold",
                "Expand One Level",
                "Collapse One Level",
                "Expand All",
                "Collapse All"
            ]
        );
        let (group, view) = names(Mode::Navigate, 7);
        assert_eq!(group, "View and Panels");
        assert_eq!(view[0], "Quit", "the first command of the registry");
        assert!(view.contains(&"Keymap".to_owned()));
        assert!(view.contains(&"Save As".to_owned()));
        let (group, editing) = names(Mode::Edit, 0);
        assert_eq!(group, "Editing");
        assert!(editing.contains(&"Project".to_owned()), "a retype");
    }

    // FR-UI-01, FR-KEY-06, keybindings.md §4
    #[test]
    fn the_navigator_binds_each_key_once_to_a_command_with_a_message() {
        let mut seen = HashSet::new();
        for (command, keys) in NAVIGATOR {
            assert!(!keys.is_empty(), "{command:?}");
            for keys in *keys {
                assert!(seen.insert(*keys), "{keys}");
                assert!(!keys.contains(' '), "no sequence: {keys}");
            }
        }
        let context_menu = REGISTRY
            .iter()
            .find(|entry| entry.command == Command::ContextMenu)
            .map(|entry| {
                entry
                    .keys
                    .iter()
                    .map(|&keys| if keys == "R" { "ctrl+r" } else { keys })
                    .collect::<Vec<_>>()
            });
        assert_eq!(
            NAVIGATOR
                .iter()
                .find(|(command, _)| *command == Command::ContextMenu)
                .map(|&(_, keys)| keys.to_vec()),
            context_menu,
            "the context menu opens with the same keys everywhere, but for `Ctrl+R` in place of `R`, which the filter takes (D-151, D-164)"
        );
    }

    #[test]
    fn edit_mode_binds_single_keys() {
        for entry in REGISTRY.iter().filter(|entry| entry.mode == Mode::Edit) {
            assert!(
                entry.keys.iter().all(|keys| !keys.contains(' ')),
                "{entry:?}"
            );
        }
    }
}

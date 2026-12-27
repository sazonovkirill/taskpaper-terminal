//! Step 4.8: `?` opens the shortcuts panel in the secondary sidebar on the right, listing the
//! most useful bindings of the current mode, grouped.

use crossterm::event::{KeyCode, KeyModifiers};

use crate::support::{Harness, line, selected_rows};

const OUTLINE: &str = "Home:\n\t- Milk\n\t- Eggs\n";

/// Every screen row, without trailing blanks.
fn screen(app: &mut Harness) -> Vec<String> {
    let buffer = app.render().buffer().clone();
    (buffer.area.top()..buffer.area.bottom())
        .map(|y| line(&buffer, y))
        .collect()
}

/// The text of each screen row from column `x`, without trailing blanks.
fn right_of(app: &mut Harness, x: u16) -> Vec<String> {
    let buffer = app.render().buffer().clone();
    let area = buffer.area;
    (area.top()..area.bottom())
        .map(|y| {
            (x..area.right())
                .map(|x| buffer[(x, y)].symbol())
                .collect::<String>()
                .trim_end()
                .to_owned()
        })
        .collect()
}

/// The panel at the right of a 80×30 screen, in navigate mode, before any `Alt` key.
const NAVIGATE: [&str; 29] = [
    "│Shortcuts",
    "│ Moving",
    "│  Next Block              j, ↓",
    "│  Previous Block          k, ↑",
    "│  Collapse                h, ←",
    "│  Expand                  l, →",
    "│  First Block         gg, Home",
    "│  Last Block            G, End",
    "│ Folding",
    "│  Toggle Fold                '",
    "│  Expand All                 +",
    "│  Collapse All               _",
    "│ Zoom and History",
    "│  Zoom In                ., gz",
    "│  Zoom Out               ,, gu",
    "│  Go Home           Ctrl+', gh",
    "│  Back             <, H, Alt+←",
    "│  Forward          >, L, Alt+→",
    "│  Go to Today           gt, gT",
    "│  Go to Upcoming            gU",
    "│  Go to Overdue             gO",
    "│  Go to Colors              gC",
    "│  Go to Logbook             gL",
    "│  Go to Starred             gS",
    "│ ↓ more                      )",
    "│",
    "│ No Alt key seen yet: on macOS",
    "│ set Option as Meta or Esc+",
    "│ Kitty keyboard protocol: off",
];

// FR-KEY-04, D-28, ui.md §1, §4
#[test]
fn question_mark_opens_the_shortcuts_panel_at_the_right_and_closes_it_again() {
    let mut app = Harness::with_text(OUTLINE, 80, 30);
    let before = screen(&mut app);
    app.type_keys("?");
    assert_eq!(right_of(&mut app, 48)[..29], NAVIGATE);
    let rows = screen(&mut app);
    assert_eq!(
        rows[3],
        "    - Milk                                      │  Previous Block          k, ↑"
    );
    assert_eq!(rows[29], before[29], "the status line keeps the full width");
    app.type_keys("j");
    assert_eq!(
        right_of(&mut app, 48)[..29],
        NAVIGATE,
        "keys still navigate"
    );
    assert!(screen(&mut app)[3].starts_with("▌   - Milk "));
    app.type_keys("k?");
    assert_eq!(screen(&mut app), before);
}

// FR-KEY-04
#[test]
fn esc_closes_the_panel_before_clearing_the_selection() {
    let mut app = Harness::with_text(OUTLINE, 80, 30);
    app.press(KeyCode::Down, KeyModifiers::SHIFT);
    app.type_keys("?");
    app.press(KeyCode::Esc, KeyModifiers::NONE);
    let rows = screen(&mut app);
    assert!(
        !rows.iter().any(|row| row.contains("Shortcuts")),
        "{rows:#?}"
    );
    assert_eq!(selected_rows(&mut app), ["Home:"], "the selection stays");
    app.press(KeyCode::Esc, KeyModifiers::NONE);
    assert_eq!(selected_rows(&mut app), Vec::<String>::new());
}

// FR-KEY-04: the panel follows the mode, and `?` is typed while editing.
#[test]
fn the_panel_lists_edit_modes_bindings_while_editing() {
    let mut app = Harness::with_text(OUTLINE, 80, 30);
    app.type_keys("j?");
    app.press(KeyCode::Enter, KeyModifiers::NONE);
    app.type_keys("?");
    assert_eq!(
        right_of(&mut app, 48)[..20],
        [
            "│Shortcuts",
            "│ Editing",
            "│  Stop Editing      Enter, Esc",
            "│  Add N… Ctrl+Enter, Alt+Enter",
            "│  Toggle … Shift+Enter, Ctrl+N",
            "│  Edit Previous Block        ↑",
            "│  Edit Next Block            ↓",
            "│  Command Menu               /",
            "│  Cycle Type            Ctrl+T",
            "│  Bold                  Ctrl+B",
            "│  Inline Code    Alt+`, Ctrl+G",
            "│ Structure",
            "│  Indent                   Tab",
            "│  Outdent            Shift+Tab",
            "│  Undo                  Ctrl+Z",
            "│  Redo                  Ctrl+Y",
            "│  Copy                  Ctrl+C",
            "│  Paste Below           Ctrl+V",
            "│ View and Panels",
            "│  Quit                  Ctrl+Q",
        ]
    );
    assert!(screen(&mut app)[3].contains("- Milk?"), "typed");
    app.press(KeyCode::Esc, KeyModifiers::NONE);
    assert_eq!(right_of(&mut app, 48)[1], "│ Moving", "still open");
}

// FR-KEY-04, ui.md §1: below 80 columns the panel covers the right of the outline.
#[test]
fn a_narrow_screen_draws_the_panel_over_the_outline_and_scrolls_the_list() {
    let mut app = Harness::with_text("- A task with a rather long name\n", 60, 12);
    app.type_keys("?");
    assert_eq!(
        screen(&mut app)[..11],
        [
            "  ⌂                         │Shortcuts",
            "────────────────────────────│ Moving",
            "▌ - A task with a rather lon│  Next Block              j, ↓",
            "                            │  Previous Block          k, ↑",
            "                            │  Collapse                h, ←",
            "                            │  Expand                  l, →",
            "                            │ ↓ more                      )",
            "                            │",
            "                            │ No Alt key seen yet: on macOS",
            "                            │ set Option as Meta or Esc+",
            "                            │ Kitty keyboard protocol: off",
        ]
    );
}

// ui.md §1: below 40×10 only the pane and the status line are drawn.
#[test]
fn a_tiny_screen_has_no_room_for_the_panel() {
    for (width, height) in [(39, 20), (60, 9)] {
        let mut app = Harness::with_text(OUTLINE, width, height);
        let before = screen(&mut app);
        app.type_keys("?");
        assert_eq!(screen(&mut app), before, "{width}×{height}");
    }
}

// ui.md §4, keybindings.md §1
#[test]
fn the_panel_notes_once_alt_arrives_and_whether_the_kitty_protocol_is_on() {
    let mut app = Harness::with_text(OUTLINE, 80, 30);
    app.tui = app.tui.with_kitty_keyboard(true);
    app.type_keys("?");
    app.press(KeyCode::Char('j'), KeyModifiers::ALT);
    let panel = right_of(&mut app, 48);
    assert_eq!(
        panel[26..],
        [
            "│ ↓ more                      )",
            "│",
            "│ Kitty keyboard protocol: on",
            ""
        ],
        "the Alt note is gone, so the list is longer"
    );
    assert_eq!(panel[25], "│  Go to Inbox               gi");
}

// D-54: the date prompt's panel spans the screen under the shortcuts panel.
#[test]
fn the_date_prompt_spans_the_screen_below_the_panel() {
    let mut app = Harness::with_text(OUTLINE, 80, 30);
    app.type_keys("?md");
    let rows = screen(&mut app);
    assert!(
        rows[25].starts_with('┌') && rows[25].ends_with('┐'),
        "{rows:#?}"
    );
    assert!(
        rows[24].ends_with("│ Kitty keyboard protocol: off"),
        "the shortcuts panel ends above it: {rows:#?}"
    );
}

// FR-KEY-04
#[test]
fn a_list_that_just_fits_is_not_cut_short() {
    let mut app = Harness::with_text(OUTLINE, 80, 25);
    app.type_keys("?");
    app.press(KeyCode::Enter, KeyModifiers::NONE);
    let panel = right_of(&mut app, 48);
    assert_eq!(panel[19..21], ["│  Quit                  Ctrl+Q", "│"]);
    assert_eq!(panel[23], "│ Kitty keyboard protocol: off");
}

/// Types each character of `keys`, drawing the screen after each as the event loop does, so the
/// panel knows its page.
fn drawn(app: &mut Harness, keys: &str) {
    for c in keys.chars() {
        app.render();
        app.type_keys(&c.to_string());
    }
}

// FR-KEY-04, D-55: `)` and `(` scroll a list taller than the panel a page at a time, and lines
// say where more are hidden.
#[test]
fn parentheses_scroll_the_list_a_page_at_a_time_and_more_lines_say_what_is_hidden() {
    let mut app = Harness::with_text(OUTLINE, 60, 12);
    app.type_keys("?");
    drawn(&mut app, ")");
    assert_eq!(
        right_of(&mut app, 28)[1..7],
        [
            "│ ↑ more                      (",
            "│  Expand                  l, →",
            "│  First Block         gg, Home",
            "│  Last Block            G, End",
            "│ Folding",
            "│ ↓ more                      )",
        ],
        "a page is the four lines between the more lines"
    );
    drawn(&mut app, "(");
    assert_eq!(
        right_of(&mut app, 28)[1..3],
        ["│ Moving", "│  Next Block              j, ↓"]
    );
    drawn(&mut app, "((");
    assert_eq!(right_of(&mut app, 28)[1], "│ Moving", "the top stops it");
    drawn(&mut app, &")".repeat(20));
    let panel = right_of(&mut app, 28);
    assert_eq!(
        panel[1..7],
        [
            "│ ↑ more                      (",
            "│  Open Settings             g,",
            "│  … Ctrl+|, M, Shift+F10, Menu",
            "│  Open in Ne… Ctrl+\\, Ctrl+W v",
            "│  Close Pa… Ctrl+W c, Ctrl+W q",
            "│  Quit                  Ctrl+Q",
        ],
        "the end stops it, with no more line below"
    );
    drawn(&mut app, "(");
    assert_eq!(
        right_of(&mut app, 28)[6],
        "│ ↓ more                      )",
        "one page up from the end"
    );
    app.type_keys("j");
    assert_eq!(
        right_of(&mut app, 28)[6],
        "│ ↓ more                      )",
        "keys still navigate"
    );
}

// D-158: on a screen 160 columns wide the panel is 40 columns and shows the edit-mode commands
// on `Enter` with modifiers whole.
#[test]
fn a_wide_panel_names_the_enter_commands_whole() {
    let mut app = Harness::with_text(OUTLINE, 160, 30);
    app.type_keys("?");
    app.press(KeyCode::Enter, KeyModifiers::NONE);
    assert_eq!(
        right_of(&mut app, 120)[3..5],
        [
            "│  Add Next Block Ctrl+Enter, Alt+Enter",
            "│  Toggle Note      Shift+Enter, Ctrl+N",
        ]
    );
}

// D-55: the panel opens again at the top, and while editing, where `)` and `(` type, the more
// lines name no keys.
#[test]
fn the_panel_reopens_at_the_top_and_names_no_keys_while_editing() {
    let mut app = Harness::with_text(OUTLINE, 60, 12);
    app.type_keys("?");
    drawn(&mut app, "))??");
    assert_eq!(right_of(&mut app, 28)[1], "│ Moving");
    app.press(KeyCode::Enter, KeyModifiers::NONE);
    app.type_keys(")");
    assert_eq!(
        right_of(&mut app, 28)[1..7],
        [
            "│ Editing",
            "│  Stop Editing      Enter, Esc",
            "│  Add N… Ctrl+Enter, Alt+Enter",
            "│  Toggle … Shift+Enter, Ctrl+N",
            "│  Edit Previous Block        ↑",
            "│ ↓ more",
        ]
    );
    assert!(screen(&mut app)[2].contains("Home):"), "typed");
}

// ui.md §4, D-55: the list of another mode starts at its top, since nothing scrolls it while
// editing.
#[test]
fn starting_to_edit_shows_the_edit_list_from_its_top() {
    let mut app = Harness::with_text(OUTLINE, 60, 12);
    app.type_keys("?");
    drawn(&mut app, "))");
    assert_eq!(right_of(&mut app, 28)[1], "│ ↑ more                      (");
    app.press(KeyCode::Enter, KeyModifiers::NONE);
    assert_eq!(
        right_of(&mut app, 28)[1..3],
        ["│ Editing", "│  Stop Editing      Enter, Esc"]
    );
}

// D-55: while the Navigator or a popup has the keys, `)` and `(` do not scroll, and the more line
// names no keys.
#[test]
fn the_more_line_names_no_keys_while_the_navigator_or_a_popup_has_them() {
    let more = |app: &mut Harness| {
        screen(app).into_iter().find_map(|row| {
            row.split_once("│ ↓ more")
                .map(|(_, keys)| keys.trim().to_owned())
        })
    };
    let mut app = Harness::with_text(OUTLINE, 100, 12);
    app.type_keys("?");
    assert_eq!(more(&mut app).as_deref(), Some(")"));
    app.press(KeyCode::Char('k'), KeyModifiers::CONTROL);
    assert_eq!(
        more(&mut app).as_deref(),
        Some(""),
        "the Navigator has the keys"
    );
    app.press(KeyCode::Esc, KeyModifiers::NONE);
    app.press(KeyCode::Char('p'), KeyModifiers::CONTROL);
    assert_eq!(
        more(&mut app).as_deref(),
        Some(""),
        "Go to Symbol has the keys"
    );
}

// FR-KEY-04, ui.md §4, keybindings.md §4: the panel lists the keys of the Navigator or picker
// that has them, and the outline's again once it closes.
#[test]
fn the_panel_lists_the_keys_of_the_open_navigator_or_picker() {
    let mut app = Harness::with_text(OUTLINE, 100, 30);
    app.type_keys("?");
    app.press(KeyCode::Char('k'), KeyModifiers::CONTROL);
    assert_eq!(
        right_of(&mut app, 68)[..14],
        [
            "│Shortcuts",
            "│ Navigator",
            "│  Next Entry         ↓, Ctrl+N",
            "│  Previous Entry     ↑, Ctrl+P",
            "│  Collapse Entry             ←",
            "│  Expand Entry               →",
            "│  Go to Entry            Enter",
            "│  \\, Alt+Enter, Ctrl+V, Ctrl+T",
            "│  Erase Filter Char… Backspace",
            "│  Return to Outline        Esc",
            "│  l+|, Ctrl+R, Shift+F10, Menu",
            "│  Open Navigator     Ctrl+K, |",
            "│  Quit                  Ctrl+Q",
            "│",
        ]
    );
    app.press(KeyCode::Esc, KeyModifiers::NONE);
    app.type_keys("gs");
    let picker = |open: Option<&'static str>| {
        [
            "│Shortcuts",
            "│ Pickers and Palettes",
            "│  Next Entry         ↓, Ctrl+N",
            "│  Previous Entry     ↑, Ctrl+P",
            "│  Choose Entry           Enter",
        ]
        .into_iter()
        .chain(open)
        .chain([
            "│  Close                    Esc",
            "│  Erase Filter Char… Backspace",
            "│  Quit                  Ctrl+Q",
            "│",
        ])
        .collect::<Vec<_>>()
    };
    let go_to_symbol = picker(Some("│  O… Alt+Enter, Ctrl+V, Ctrl+T"));
    assert_eq!(right_of(&mut app, 68)[..10], go_to_symbol, "Go to Symbol");
    app.press(KeyCode::Esc, KeyModifiers::NONE);
    app.type_keys("mc");
    assert_eq!(
        right_of(&mut app, 68)[..9],
        picker(None),
        "the color picker"
    );
    app.press(KeyCode::Esc, KeyModifiers::NONE);
    assert_eq!(right_of(&mut app, 68)[1], "│ Moving", "the outline's again");
}

// FR-KEY-04, ui.md §4, keybindings.md §4: the Edit Node dialog, Quick Add and the date prompt type
// the outline's keys as text, so the panel lists their own keys while they are open.
#[test]
fn the_panel_lists_the_keys_of_the_open_edit_node_dialog_quick_add_or_date_prompt() {
    let dialog = |name: &'static str, keys: &[&'static str]| {
        ["│Shortcuts", name]
            .into_iter()
            .chain(keys.iter().copied())
            .chain([
                "│  Paste                 Ctrl+V",
                "│  Quit                  Ctrl+Q",
                "│",
            ])
            .collect::<Vec<_>>()
    };
    let mut app = Harness::with_text(OUTLINE, 100, 30);
    app.type_keys("?e");
    assert_eq!(
        right_of(&mut app, 68)[..10],
        dialog(
            "│ Edit Node",
            &[
                "│  Next Row              Tab, ↓",
                "│  Previous Row    Shift+Tab, ↑",
                "│  Cycle Type            Ctrl+T",
                "│  Save                   Enter",
                "│  Cancel                   Esc",
            ]
        )
    );
    app.press(KeyCode::Esc, KeyModifiers::NONE);
    assert_eq!(right_of(&mut app, 68)[1], "│ Moving", "the outline's again");
    let mut app = Harness::with_text("INBOX: @inbox\n", 100, 30);
    app.type_keys("?q");
    assert_eq!(
        right_of(&mut app, 68)[..8],
        dialog(
            "│ Quick Add",
            &[
                "│  Add                    Enter",
                "│  Choose Project           Tab",
                "│  Cancel                   Esc",
            ]
        )
    );
    app.press(KeyCode::Esc, KeyModifiers::NONE);
    app.type_keys("md");
    assert_eq!(
        right_of(&mut app, 68)[..7],
        dialog(
            "│ Date Prompt",
            &[
                "│  Set Date               Enter",
                "│  Cancel                   Esc",
            ]
        )
    );
}

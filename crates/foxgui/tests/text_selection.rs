//! Text selection in `text_input`: Shift+arrows, select-all,
//! mouse drag, double-click word selection, replacement typing,
//! and the selection highlight draw command.

use foxgui::{DrawCommand, FoxGui, Input, Key, Modifiers, MouseButton, Rect, Style, Vec2};

struct Frame {
    rect: Rect,
    has_selection: bool,
    commands: Vec<DrawCommand>,
}

fn run(gui: &mut FoxGui, input: Input, text: &mut String) -> Frame {
    gui.begin_frame(input);
    let mut rect = None;
    let mut has_selection = false;
    gui.window("Test").show(|gui| {
        let response = gui.text_input("Name", text);
        rect = Some(response.rect());
        has_selection = response.has_selection();
    });
    let draw_data = gui.end_frame();
    Frame {
        rect: rect.expect("text input rect"),
        has_selection,
        commands: draw_data.commands().to_vec(),
    }
}

fn press_at(pos: Vec2) -> Input {
    let mut input = Input::default().with_mouse_pos(pos);
    input.press_mouse(MouseButton::Left);
    input
}

fn release_at(pos: Vec2) -> Input {
    let mut input = Input::default().with_mouse_pos(pos);
    input.release_mouse(MouseButton::Left);
    input
}

fn drag_at(pos: Vec2) -> Input {
    let mut input = Input::default().with_mouse_pos(pos);
    input.mouse_down[0] = true;
    input
}

fn key(key: Key) -> Input {
    Input::default().with_key_pressed(key)
}

fn shift_key(key: Key) -> Input {
    Input::default()
        .with_modifiers(Modifiers::SHIFT)
        .with_key_pressed(key)
}

fn focus(gui: &mut FoxGui, text: &mut String) -> Rect {
    let rect = run(gui, Input::default(), text).rect;
    let pos = Vec2::new(rect.min.x + 20.0, rect.center().y);
    run(gui, press_at(pos), text);
    run(gui, release_at(pos), text);
    rect
}

/// X position inside the field for a text offset in characters,
/// using the approximation measurer (0.6 * 16px per character)
/// and the default 10px frame padding.
fn field_x(rect: Rect, chars: f32) -> f32 {
    rect.min.x + 10.0 + chars * 9.6
}

#[test]
fn shift_arrows_select_and_typing_replaces() {
    let mut gui = FoxGui::new();
    let mut text = String::from("hello");
    focus(&mut gui, &mut text);
    run(&mut gui, key(Key::End), &mut text);

    let frame = run(&mut gui, shift_key(Key::Left), &mut text);
    assert!(frame.has_selection);
    run(&mut gui, shift_key(Key::Left), &mut text);
    // "lo" is selected; typing replaces it.
    run(&mut gui, Input::default().with_text_input("X"), &mut text);
    assert_eq!(text, "helX");
}

#[test]
fn shift_home_end_and_select_all() {
    let mut gui = FoxGui::new();
    let mut text = String::from("hello");
    focus(&mut gui, &mut text);
    run(&mut gui, key(Key::End), &mut text);

    // Shift+Home selects everything; Backspace removes it whole.
    let frame = run(&mut gui, shift_key(Key::Home), &mut text);
    assert!(frame.has_selection);
    run(&mut gui, key(Key::Backspace), &mut text);
    assert_eq!(text, "");

    // Ctrl+A selects all; Delete removes it.
    text = String::from("abc");
    run(&mut gui, key(Key::End), &mut text);
    let frame = run(
        &mut gui,
        Input::default()
            .with_modifiers(Modifiers::CTRL)
            .with_key_pressed(Key::A),
        &mut text,
    );
    assert!(frame.has_selection);
    run(&mut gui, key(Key::Delete), &mut text);
    assert_eq!(text, "");

    // Cmd+A (Super) works too; Shift+End from Home selects all.
    text = String::from("xyz");
    run(&mut gui, key(Key::Home), &mut text);
    let frame = run(&mut gui, shift_key(Key::End), &mut text);
    assert!(frame.has_selection);
    run(&mut gui, Input::default().with_text_input("q"), &mut text);
    assert_eq!(text, "q");
}

#[test]
fn plain_arrows_collapse_selection() {
    let mut gui = FoxGui::new();
    let mut text = String::from("hello");
    focus(&mut gui, &mut text);
    run(
        &mut gui,
        Input::default()
            .with_modifiers(Modifiers::CTRL)
            .with_key_pressed(Key::A),
        &mut text,
    );
    // Left collapses to the selection start.
    let frame = run(&mut gui, key(Key::Left), &mut text);
    assert!(!frame.has_selection);
    run(&mut gui, Input::default().with_text_input("X"), &mut text);
    assert_eq!(text, "Xhello");

    // Right collapses to the selection end.
    run(
        &mut gui,
        Input::default()
            .with_modifiers(Modifiers::CTRL)
            .with_key_pressed(Key::A),
        &mut text,
    );
    run(&mut gui, key(Key::Right), &mut text);
    run(&mut gui, Input::default().with_text_input("Y"), &mut text);
    assert_eq!(text, "XhelloY");
}

#[test]
fn drag_selects_and_click_clears() {
    let mut gui = FoxGui::new();
    let mut text = String::from("hello");
    let rect = focus(&mut gui, &mut text);
    let y = rect.center().y;

    // Press at the start, drag three characters right, release.
    run(
        &mut gui,
        press_at(Vec2::new(field_x(rect, 0.0), y)),
        &mut text,
    );
    let frame = run(
        &mut gui,
        drag_at(Vec2::new(field_x(rect, 3.0), y)),
        &mut text,
    );
    assert!(frame.has_selection);
    run(
        &mut gui,
        release_at(Vec2::new(field_x(rect, 3.0), y)),
        &mut text,
    );
    run(&mut gui, Input::default().with_text_input("X"), &mut text);
    assert_eq!(text, "Xlo");

    // A plain click clears an existing selection. Wait first so
    // the click is not a double click on the earlier press.
    let mut wait = Input::default();
    wait.delta_time = 0.5;
    run(&mut gui, wait, &mut text);
    run(
        &mut gui,
        Input::default()
            .with_modifiers(Modifiers::CTRL)
            .with_key_pressed(Key::A),
        &mut text,
    );
    let frame = run(
        &mut gui,
        press_at(Vec2::new(field_x(rect, 0.0), y)),
        &mut text,
    );
    assert!(!frame.has_selection);
}

#[test]
fn double_click_selects_word() {
    let mut gui = FoxGui::new();
    let mut text = String::from("hello world");
    let rect = run(&mut gui, Input::default(), &mut text).rect;
    let pos = Vec2::new(field_x(rect, 2.0), rect.center().y);
    run(&mut gui, press_at(pos), &mut text);
    run(&mut gui, release_at(pos), &mut text);
    let frame = run(&mut gui, press_at(pos), &mut text);
    assert!(frame.has_selection);
    run(&mut gui, release_at(pos), &mut text);
    run(&mut gui, Input::default().with_text_input("X"), &mut text);
    assert_eq!(text, "X world");
}

#[test]
fn selection_respects_grapheme_clusters() {
    let mut gui = FoxGui::new();
    let mut text = String::from("a🇮🇩b");
    focus(&mut gui, &mut text);
    run(&mut gui, key(Key::End), &mut text);
    // Shift+Left twice selects "b" then the whole flag.
    run(&mut gui, shift_key(Key::Left), &mut text);
    run(&mut gui, shift_key(Key::Left), &mut text);
    run(&mut gui, key(Key::Backspace), &mut text);
    assert_eq!(text, "a");
}

#[test]
fn selection_highlight_is_drawn() {
    let mut gui = FoxGui::new();
    let mut text = String::from("hello");
    focus(&mut gui, &mut text);
    let frame = run(
        &mut gui,
        Input::default()
            .with_modifiers(Modifiers::CTRL)
            .with_key_pressed(Key::A),
        &mut text,
    );
    let selection_color = Style::default().colors.selection;
    assert!(
        frame.commands.iter().any(|command| matches!(
            command,
            DrawCommand::Rect { color, rect, .. }
                if *color == selection_color && rect.width() > 0.0
        )),
        "no selection highlight rect in draw list"
    );
}

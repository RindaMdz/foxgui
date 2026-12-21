//! Grapheme-cluster cursor behaviour in `text_input`: arrows,
//! Backspace, and Delete move/remove whole clusters, and mouse
//! clicks land on cluster boundaries.

use foxgui::{FoxGui, Input, Key, MouseButton, Rect, Vec2};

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

fn key(key: Key) -> Input {
    let mut input = Input::default();
    input.keys_pressed.push(key);
    input
}

fn run(gui: &mut FoxGui, input: Input, text: &mut String) -> Rect {
    gui.begin_frame(input);
    let mut rect = None;
    gui.window("Test").show(|gui| {
        rect = Some(gui.text_input("Name", text).rect());
    });
    gui.end_frame();
    rect.expect("text input rect")
}

fn focus(gui: &mut FoxGui, text: &mut String) -> Rect {
    let rect = run(gui, Input::default(), text);
    // Click inside the field (left part of the widget rect).
    let pos = Vec2::new(rect.min.x + 20.0, rect.center().y);
    run(gui, press_at(pos), text);
    run(gui, release_at(pos), text);
    rect
}

#[test]
fn backspace_removes_whole_cluster() {
    let mut gui = FoxGui::new();
    // "cafe" + combining acute on the e, then a flag.
    let mut text = String::from("cafe\u{301}🇮🇩");
    focus(&mut gui, &mut text);
    run(&mut gui, key(Key::End), &mut text);

    run(&mut gui, key(Key::Backspace), &mut text);
    assert_eq!(text, "cafe\u{301}", "flag removed as one cluster");

    run(&mut gui, key(Key::Backspace), &mut text);
    assert_eq!(text, "caf", "e + combining acute removed together");
}

#[test]
fn arrows_and_delete_move_by_cluster() {
    let mut gui = FoxGui::new();
    let family = "👨\u{200D}👩\u{200D}👧";
    let mut text = format!("a{family}b");
    focus(&mut gui, &mut text);
    run(&mut gui, key(Key::End), &mut text);

    // Left once crosses 'b'; left again crosses the whole family.
    run(&mut gui, key(Key::Left), &mut text);
    run(&mut gui, key(Key::Left), &mut text);
    // Typing here proves the cursor sits before the family.
    run(&mut gui, Input::default().with_text_input("X"), &mut text);
    assert_eq!(text, format!("aX{family}b"));

    // Right crosses the family in one step; Delete removes 'b'.
    run(&mut gui, key(Key::Right), &mut text);
    run(&mut gui, key(Key::Delete), &mut text);
    assert_eq!(text, format!("aX{family}"));
}

#[test]
fn click_places_cursor_on_cluster_boundary() {
    let mut gui = FoxGui::new();
    let mut text = String::from("🇮🇩🇯🇵");
    let rect = run(&mut gui, Input::default(), &mut text);
    // Click near the very start of the field: cursor must land on
    // boundary 0 or after the first flag, never inside a flag.
    // Typing then reveals where it landed.
    let pos = Vec2::new(rect.min.x + 6.0, rect.center().y);
    run(&mut gui, press_at(pos), &mut text);
    run(&mut gui, release_at(pos), &mut text);
    run(&mut gui, Input::default().with_text_input("X"), &mut text);
    assert!(
        text == "X🇮🇩🇯🇵" || text == "🇮🇩X🇯🇵",
        "cursor landed inside a cluster: {text:?}"
    );
}

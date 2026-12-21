//! Regression tests for input correctness: AltGr text, key repeats,
//! NaN/inf input sanitization, balanced push/pop stacks, and
//! suppressed widgets not mutating application values.

use foxgui::{DrawCommand, FoxGui, Input, Key, Modifiers, MouseButton, Rect, Vec2};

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

struct TextFrame {
    rect: Rect,
    has_selection: bool,
}

fn text_frame(gui: &mut FoxGui, input: Input, text: &mut String) -> TextFrame {
    gui.begin_frame(input);
    let mut rect = None;
    let mut has_selection = false;
    gui.window("Test").show(|gui| {
        let response = gui.text_input("Name", text);
        rect = Some(response.rect());
        has_selection = response.has_selection();
    });
    gui.end_frame();
    TextFrame {
        rect: rect.expect("text input rect"),
        has_selection,
    }
}

fn focus_text(gui: &mut FoxGui, text: &mut String) {
    let rect = text_frame(gui, Input::default(), text).rect;
    let pos = Vec2::new(rect.min.x + 20.0, rect.center().y);
    text_frame(gui, press_at(pos), text);
    text_frame(gui, release_at(pos), text);
    text_frame(gui, Input::default().with_key_pressed(Key::End), text);
}

// ---------------------------------------------------------------------
// AltGr and shortcuts
// ---------------------------------------------------------------------

#[test]
fn altgr_text_is_inserted_not_treated_as_shortcut() {
    let mut gui = FoxGui::new();
    let mut text = String::from("hi");
    focus_text(&mut gui, &mut text);

    // Ctrl+Alt is AltGr on Windows: the characters it produces are
    // typed text. The accompanying Key::A must not select all.
    let altgr = Modifiers {
        ctrl: true,
        alt: true,
        ..Modifiers::NONE
    };
    assert!(altgr.is_altgr());
    let input = Input::default()
        .with_modifiers(altgr)
        .with_text_input("@\u{20ac}")
        .with_key_pressed(Key::A);
    let frame = text_frame(&mut gui, input, &mut text);
    assert_eq!(text, "hi@\u{20ac}");
    assert!(!frame.has_selection);
}

#[test]
fn ctrl_shortcut_text_is_not_inserted_and_select_all_works() {
    let mut gui = FoxGui::new();
    let mut text = String::from("hello");
    focus_text(&mut gui, &mut text);

    // Plain Ctrl+A is a shortcut: even if a backend wrongly also
    // reports the letter as text, it must not be inserted.
    let input = Input::default()
        .with_modifiers(Modifiers::CTRL)
        .with_text_input("a")
        .with_key_pressed(Key::A);
    let frame = text_frame(&mut gui, input, &mut text);
    assert_eq!(text, "hello");
    assert!(frame.has_selection);
}

// ---------------------------------------------------------------------
// Key repeats in one frame
// ---------------------------------------------------------------------

#[test]
fn repeated_keys_in_one_frame_all_apply() {
    let mut gui = FoxGui::new();
    let mut text = String::from("hello");
    focus_text(&mut gui, &mut text);

    // Two Backspace press events (initial + repeat, batched into
    // one frame) delete two characters.
    let mut input = Input::default();
    input.keys_pressed = vec![Key::Backspace, Key::Backspace];
    text_frame(&mut gui, input, &mut text);
    assert_eq!(text, "hel");

    // Two Left repeats move the cursor two positions.
    let mut input = Input::default();
    input.keys_pressed = vec![Key::Left, Key::Left];
    text_frame(&mut gui, input, &mut text);
    text_frame(&mut gui, Input::default().with_text_input("X"), &mut text);
    assert_eq!(text, "hXel");
}

#[test]
fn repeated_slider_arrows_step_per_press_event() {
    let mut gui = FoxGui::new();
    let mut value = 0.5_f32;
    let run = |gui: &mut FoxGui, input: Input, value: &mut f32| {
        gui.begin_frame(input);
        let mut rect = None;
        gui.window("Test").show(|gui| {
            rect = Some(gui.slider("Volume", value, 0.0..=1.0).rect());
        });
        gui.end_frame();
        rect.expect("slider rect")
    };

    let rect = run(&mut gui, Input::default(), &mut value);
    // Click the label area (right of the 180px track): focus only.
    let label_pos = Vec2::new(rect.min.x + 195.0, rect.center().y);
    run(&mut gui, press_at(label_pos), &mut value);
    run(&mut gui, release_at(label_pos), &mut value);
    assert_eq!(value, 0.5);

    let mut input = Input::default();
    input.keys_pressed = vec![Key::Right, Key::Right, Key::Right];
    run(&mut gui, input, &mut value);
    // Three steps of span/100 each.
    assert!((value - 0.53).abs() < 1e-6, "value = {value}");
}

// ---------------------------------------------------------------------
// NaN/inf sanitization
// ---------------------------------------------------------------------

fn assert_command_finite(command: &DrawCommand) {
    let finite = |v: Vec2| v.x.is_finite() && v.y.is_finite();
    match command {
        DrawCommand::Rect {
            rect,
            rounding,
            border_width,
            ..
        } => {
            assert!(finite(rect.min) && finite(rect.size), "{command:?}");
            assert!(rounding.is_finite() && border_width.is_finite());
        }
        DrawCommand::Circle { center, radius, .. } => {
            assert!(finite(*center) && radius.is_finite(), "{command:?}");
        }
        DrawCommand::Line {
            from, to, width, ..
        } => {
            assert!(finite(*from) && finite(*to) && width.is_finite());
        }
        DrawCommand::Text { pos, font_size, .. } => {
            assert!(finite(*pos) && font_size.is_finite(), "{command:?}");
        }
        DrawCommand::PushClip { rect } => {
            assert!(finite(rect.min) && finite(rect.size), "{command:?}");
        }
        DrawCommand::PopClip => {}
        _ => {}
    }
}

#[test]
fn non_finite_input_never_reaches_draw_data() {
    let mut gui = FoxGui::new();
    let mut input = Input::new(Vec2::new(f32::NAN, -10.0));
    input.mouse_pos = Vec2::new(f32::INFINITY, f32::NAN);
    input.scroll_delta = Vec2::new(f32::NAN, f32::INFINITY);
    input.delta_time = f32::INFINITY;
    input.pixels_per_point = 1e30;
    gui.begin_frame(input);

    // The sanitized values are what the application sees, too.
    assert_eq!(gui.input().window_size, Vec2::new(0.0, 0.0));
    assert_eq!(gui.input().scroll_delta, Vec2::ZERO);
    assert_eq!(gui.input().delta_time, 0.0);
    assert_eq!(gui.input().pixels_per_point, 16.0);
    assert_eq!(gui.elapsed_time(), 0.0);

    let mut value = 2.0_f32;
    let mut text = String::from("hi");
    gui.window("Panel")
        .position(Vec2::new(f32::NAN, f32::INFINITY))
        .size(Vec2::new(f32::INFINITY, f32::NAN))
        .show(|gui| {
            gui.label("Hello");
            gui.button("Click");
            gui.slider("Volume", &mut value, 0.0..=1.0);
            gui.text_input("Name", &mut text);
        });
    let draw_data = gui.end_frame();
    assert_eq!(draw_data.window_size, Vec2::new(0.0, 0.0));
    assert_eq!(draw_data.pixels_per_point, 16.0);
    assert!(!draw_data.commands().is_empty());
    for command in draw_data.commands() {
        assert_command_finite(command);
    }
}

#[test]
fn reasonable_input_values_pass_through_unchanged() {
    let mut gui = FoxGui::new();
    let mut input = Input::new(Vec2::new(1024.0, 768.0))
        .with_mouse_pos(Vec2::new(-5.0, 20.0))
        .with_scroll_delta(Vec2::new(1.0, -2.0))
        .with_pixels_per_point(2.0);
    input.delta_time = 0.25;
    gui.begin_frame(input);
    assert_eq!(gui.input().window_size, Vec2::new(1024.0, 768.0));
    assert_eq!(gui.input().mouse_pos, Vec2::new(-5.0, 20.0));
    assert_eq!(gui.input().scroll_delta, Vec2::new(1.0, -2.0));
    assert_eq!(gui.input().delta_time, 0.25);
    assert_eq!(gui.input().pixels_per_point, 2.0);
    assert_eq!(gui.elapsed_time(), 0.25);
    gui.end_frame();
}

#[test]
fn nan_scroll_delta_does_not_reset_window_scroll() {
    let mut gui = FoxGui::new();
    let run = |gui: &mut FoxGui, input: Input| {
        gui.begin_frame(input);
        let mut first_y = None;
        gui.window("Scroll").show(|gui| {
            for i in 0..30 {
                let rect = gui.label(&format!("Line {i}")).rect();
                if i == 0 {
                    first_y = Some(rect.min.y);
                }
            }
        });
        gui.end_frame();
        first_y.expect("first label y")
    };

    let top = run(&mut gui, Input::default());
    let wheel = Input::default()
        .with_mouse_pos(Vec2::new(100.0, 100.0))
        .with_scroll_delta(Vec2::new(0.0, 5.0));
    let scrolled = run(&mut gui, wheel);
    assert!(scrolled < top, "content scrolled: {top} -> {scrolled}");

    let nan_wheel = Input::default()
        .with_mouse_pos(Vec2::new(100.0, 100.0))
        .with_scroll_delta(Vec2::new(f32::NAN, f32::NAN));
    let after_nan = run(&mut gui, nan_wheel);
    assert_eq!(after_nan, scrolled, "NaN scroll must not reset scroll");
}

// ---------------------------------------------------------------------
// Balanced push/pop stacks
// ---------------------------------------------------------------------

#[test]
#[should_panic(expected = "unbalanced push/pop inside window")]
fn unbalanced_push_id_inside_window_panics() {
    let mut gui = FoxGui::new();
    gui.begin_frame(Input::default());
    gui.window("Panel").show(|gui| {
        gui.push_id("forgotten");
        gui.button("Inside");
        // pop_id forgotten: must not leak past the window.
    });
    gui.end_frame();
}

#[test]
#[should_panic(expected = "unbalanced push/pop inside window")]
fn unbalanced_layout_inside_window_panics() {
    let mut gui = FoxGui::new();
    gui.begin_frame(Input::default());
    gui.window("Panel").show(|gui| {
        gui.begin_horizontal();
        gui.button("Inside");
        // end_horizontal forgotten.
    });
    gui.end_frame();
}

#[test]
#[should_panic(expected = "unbalanced push/pop inside window")]
fn popping_window_scope_inside_window_panics() {
    let mut gui = FoxGui::new();
    gui.begin_frame(Input::default());
    gui.window("Panel").show(|gui| {
        // Pops the window's own id scope.
        gui.pop_id();
    });
    gui.end_frame();
}

#[test]
#[should_panic(expected = "unbalanced push/pop at end_frame")]
fn unbalanced_push_id_at_top_level_panics_at_end_frame() {
    let mut gui = FoxGui::new();
    gui.begin_frame(Input::default());
    gui.push_id("forgotten");
    gui.button("Loose");
    gui.end_frame();
}

#[test]
#[should_panic(expected = "unbalanced push/pop at end_frame")]
fn unbalanced_layout_at_top_level_panics_at_end_frame() {
    let mut gui = FoxGui::new();
    gui.begin_frame(Input::default());
    gui.begin_vertical();
    gui.button("Loose");
    gui.end_frame();
}

#[test]
fn balanced_stacks_in_collapsed_and_suppressed_windows_are_fine() {
    let mut gui = FoxGui::new();
    // A scope opened before the window and closed after it is
    // balanced and must not trip the window check.
    gui.begin_frame(Input::default());
    gui.push_id("outer");
    gui.window("Collapsed").collapsed(true).show(|gui| {
        gui.push_id("inner");
        gui.horizontal(|gui| {
            gui.button("Hidden");
        });
        gui.pop_id();
        // Nested window inside the collapsed one (suppressed).
        gui.window("Nested").show(|gui| {
            gui.with_id_index(3, |gui| {
                gui.button("Deep");
            });
        });
    });
    gui.pop_id();
    gui.end_frame();

    // And the same content expanded.
    gui.begin_frame(Input::default());
    gui.window("Collapsed").collapsed(false).show(|gui| {
        gui.push_id("inner");
        gui.horizontal(|gui| {
            gui.button("Hidden");
        });
        gui.pop_id();
        gui.window("Nested").show(|gui| {
            gui.with_id_index(3, |gui| {
                gui.button("Deep");
            });
        });
    });
    gui.end_frame();
}

// ---------------------------------------------------------------------
// Suppressed widgets do not mutate values
// ---------------------------------------------------------------------

#[test]
fn suppressed_widgets_do_not_mutate_values() {
    let mut gui = FoxGui::new();
    let mut slider_value = 2.0_f32; // out of range: would clamp to 1.0
    let mut slider_int_value = 99_i32; // out of range: would clamp to 10
    let mut checked = true;
    let mut text = String::from("keep");

    let input = Input::default()
        .with_text_input("x")
        .with_key_pressed(Key::Backspace);
    gui.begin_frame(input);
    let mut responses = Vec::new();
    gui.window("Panel").collapsed(true).show(|gui| {
        responses.push(gui.slider("Volume", &mut slider_value, 0.0..=1.0));
        responses.push(gui.slider_int("Count", &mut slider_int_value, 0..=10));
        responses.push(gui.checkbox("Enabled", &mut checked));
        responses.push(gui.text_input("Name", &mut text));
    });
    gui.end_frame();

    assert_eq!(slider_value, 2.0, "suppressed slider must not clamp");
    assert_eq!(slider_int_value, 99, "suppressed slider_int must not clamp");
    assert!(checked);
    assert_eq!(text, "keep");
    assert!(
        responses.iter().all(|r| !r.changed() && !r.clicked()),
        "suppressed responses must be honest"
    );

    // Once visible again, clamping applies and reports changed.
    gui.begin_frame(Input::default());
    let mut changed = false;
    gui.window("Panel").collapsed(false).show(|gui| {
        changed = gui.slider("Volume", &mut slider_value, 0.0..=1.0).changed();
    });
    gui.end_frame();
    assert_eq!(slider_value, 1.0);
    assert!(changed, "clamping a visible slider counts as changed");
}

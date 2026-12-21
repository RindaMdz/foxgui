//! Regression tests for interaction-state semantics: duplicate
//! interactive Ids, keyboard focus ownership, and persistent state
//! of suppressed (collapsed-window) content.

use foxgui::{FoxGui, Input, Key, MouseButton, Rect, Response, Vec2};

fn input_at(pos: Vec2) -> Input {
    Input::default().with_mouse_pos(pos)
}

fn press_at(pos: Vec2) -> Input {
    let mut input = input_at(pos);
    input.press_mouse(MouseButton::Left);
    input
}

fn release_at(pos: Vec2) -> Input {
    let mut input = input_at(pos);
    input.release_mouse(MouseButton::Left);
    input
}

// ---------------------------------------------------------------------
// Duplicate interactive Ids
// ---------------------------------------------------------------------

#[test]
#[should_panic(expected = "duplicate widget id for label \"Save\"")]
fn duplicate_button_id_panics() {
    let mut gui = FoxGui::new();
    gui.begin_frame(Input::default());
    gui.button("Save");
    gui.button("Save");
    gui.end_frame();
}

#[test]
#[should_panic(expected = "duplicate widget id for label \"Name\"")]
fn duplicate_text_input_id_panics() {
    let mut gui = FoxGui::new();
    let mut first = String::new();
    let mut second = String::new();
    gui.begin_frame(Input::default());
    gui.text_input("Name", &mut first);
    gui.text_input("Name", &mut second);
    gui.end_frame();
}

#[test]
#[should_panic(expected = "duplicate widget id for label \"Panel\"")]
fn duplicate_window_title_panics() {
    let mut gui = FoxGui::new();
    gui.begin_frame(Input::default());
    gui.window("Panel").show(|_| {});
    gui.window("Panel").show(|_| {});
    gui.end_frame();
}

#[test]
fn same_label_in_different_scopes_is_not_a_duplicate() {
    let mut gui = FoxGui::new();
    let mut values = [0.0f32; 4];
    gui.begin_frame(Input::default());
    // Same label in two differently titled windows: different Ids.
    gui.window("First").show(|gui| {
        gui.slider("Volume", &mut values[0], 0.0..=1.0);
    });
    gui.window("Second").show(|gui| {
        gui.slider("Volume", &mut values[1], 0.0..=1.0);
    });
    // Same label under explicit scopes, including list indices.
    gui.with_id("left", |gui| {
        gui.button("Save");
    });
    gui.with_id("right", |gui| {
        gui.button("Save");
    });
    for index in 0..2 {
        gui.with_id_index(index, |gui| {
            gui.button("Save");
        });
    }
    // `##` identity suffixes also disambiguate.
    gui.button("Save##a");
    gui.button("Save##b");
    gui.end_frame();
}

#[test]
fn duplicate_non_interactive_widgets_are_allowed() {
    let mut gui = FoxGui::new();
    gui.begin_frame(Input::default());
    gui.label("Status");
    gui.label("Status");
    gui.separator();
    gui.separator();
    gui.end_frame();
}

// ---------------------------------------------------------------------
// Keyboard focus ownership
// ---------------------------------------------------------------------

struct FocusUi {
    text: Response,
    button: Response,
    checkbox: Response,
    slider: Response,
}

fn focus_frame(
    gui: &mut FoxGui,
    input: Input,
    name: &mut String,
    enabled: &mut bool,
    volume: &mut f32,
) -> FocusUi {
    gui.begin_frame(input);
    let mut ui = None;
    gui.window("Panel")
        .initial_position(Vec2::new(20.0, 20.0))
        .show(|gui| {
            let text = gui.text_input("Name", name);
            let button = gui.button("Save");
            let checkbox = gui.checkbox("Enabled", enabled);
            let slider = gui.slider("Volume", volume, 0.0..=1.0);
            ui = Some(FocusUi {
                text,
                button,
                checkbox,
                slider,
            });
        });
    gui.end_frame();
    ui.expect("window content built")
}

#[test]
fn only_keyboard_widgets_take_keyboard_focus() {
    let mut gui = FoxGui::new();
    let mut name = String::new();
    let mut enabled = false;
    let mut volume = 0.5;

    let ui = focus_frame(
        &mut gui,
        Input::default(),
        &mut name,
        &mut enabled,
        &mut volume,
    );
    let field = ui.text.rect().center();
    let button = ui.button.rect().center();
    let checkbox = ui.checkbox.rect().center();
    let slider = ui.slider.rect().center();

    // Clicking the text field focuses it; typing goes there.
    focus_frame(
        &mut gui,
        press_at(field),
        &mut name,
        &mut enabled,
        &mut volume,
    );
    let ui = focus_frame(
        &mut gui,
        release_at(field),
        &mut name,
        &mut enabled,
        &mut volume,
    );
    assert!(ui.text.focused());
    assert!(gui.wants_keyboard_input());
    focus_frame(
        &mut gui,
        Input::default().with_text_input("x"),
        &mut name,
        &mut enabled,
        &mut volume,
    );
    assert_eq!(name, "x");

    // Pressing a button releases text focus and takes none itself.
    let ui = focus_frame(
        &mut gui,
        press_at(button),
        &mut name,
        &mut enabled,
        &mut volume,
    );
    assert!(!ui.button.focused(), "buttons never hold keyboard focus");
    assert!(!ui.text.focused(), "button press releases text focus");
    focus_frame(
        &mut gui,
        release_at(button),
        &mut name,
        &mut enabled,
        &mut volume,
    );
    assert!(!gui.wants_keyboard_input());
    focus_frame(
        &mut gui,
        Input::default().with_text_input("y"),
        &mut name,
        &mut enabled,
        &mut volume,
    );
    assert_eq!(name, "x", "typing after button click reaches no field");

    // Same for checkbox, title bar, window body, and empty space:
    // each press releases the text focus again.
    for point in [
        checkbox,
        Vec2::new(60.0, 32.0),   // title bar
        Vec2::new(300.0, 250.0), // empty window body
        Vec2::new(700.0, 500.0), // empty space outside the window
    ] {
        focus_frame(
            &mut gui,
            press_at(field),
            &mut name,
            &mut enabled,
            &mut volume,
        );
        focus_frame(
            &mut gui,
            release_at(field),
            &mut name,
            &mut enabled,
            &mut volume,
        );
        assert!(gui.wants_keyboard_input(), "field refocused");
        focus_frame(
            &mut gui,
            press_at(point),
            &mut name,
            &mut enabled,
            &mut volume,
        );
        focus_frame(
            &mut gui,
            release_at(point),
            &mut name,
            &mut enabled,
            &mut volume,
        );
        assert!(
            !gui.wants_keyboard_input(),
            "press at {point:?} must release keyboard focus"
        );
    }

    // The slider is a keyboard consumer: clicking it focuses it and
    // arrow keys adjust the value.
    let ui = focus_frame(
        &mut gui,
        press_at(slider),
        &mut name,
        &mut enabled,
        &mut volume,
    );
    assert!(ui.slider.focused());
    assert!(gui.wants_keyboard_input());
    focus_frame(
        &mut gui,
        release_at(slider),
        &mut name,
        &mut enabled,
        &mut volume,
    );
    let before = volume;
    focus_frame(
        &mut gui,
        Input::default().with_key_pressed(Key::Right),
        &mut name,
        &mut enabled,
        &mut volume,
    );
    assert!(volume > before, "arrow key adjusts the focused slider");
}

// ---------------------------------------------------------------------
// Suppressed / programmatic window state
// ---------------------------------------------------------------------

#[test]
fn set_window_collapsed_before_first_appearance_survives_empty_frames() {
    let mut gui = FoxGui::new();
    gui.set_window_collapsed("Later", true);
    assert!(gui.is_window_collapsed("Later"));

    // Frames in which the window is not built at all.
    for _ in 0..3 {
        gui.begin_frame(Input::default());
        gui.end_frame();
    }
    assert!(
        gui.is_window_collapsed("Later"),
        "programmatic collapse must not be collected by empty frames"
    );

    // When it first appears, it is collapsed.
    gui.begin_frame(Input::default());
    gui.window("Later").show(|gui| {
        gui.label("hidden");
    });
    gui.end_frame();
    assert!(gui.is_window_collapsed("Later"));
}

fn nested_frame(gui: &mut FoxGui, input: Input, name: &mut String) -> Rect {
    gui.begin_frame(input);
    let mut rect = None;
    gui.window("Parent")
        .initial_position(Vec2::new(20.0, 20.0))
        .initial_size(Vec2::new(560.0, 440.0))
        .show(|gui| {
            gui.window("Child")
                .initial_position(Vec2::new(300.0, 200.0))
                .show(|gui| {
                    rect = Some(gui.text_input("Name", name).rect());
                });
        });
    gui.end_frame();
    rect.expect("child content built")
}

#[test]
fn suppressed_nested_window_and_widget_state_is_retained() {
    let mut gui = FoxGui::new();
    let mut name = String::from("ab");

    let rect = nested_frame(&mut gui, Input::default(), &mut name);
    // Focus via the label (right end of the rect) so the cursor
    // stays at the end of the text, then type one more character.
    let label_point = Vec2::new(rect.max().x - 4.0, rect.center().y);
    nested_frame(&mut gui, press_at(label_point), &mut name);
    nested_frame(&mut gui, release_at(label_point), &mut name);
    assert!(gui.wants_keyboard_input());
    nested_frame(&mut gui, Input::default().with_text_input("c"), &mut name);
    assert_eq!(name, "abc");

    // Collapse the parent: child window and its text field are now
    // suppressed. Focus must not stick, but persistent state must
    // survive far beyond the normal retention period.
    gui.set_window_collapsed("Parent", true);
    for _ in 0..3700 {
        nested_frame(&mut gui, Input::default(), &mut name);
    }
    assert!(
        !gui.wants_keyboard_input(),
        "suppressed field must not keep keyboard focus"
    );

    gui.set_window_collapsed("Parent", false);
    let rect_after = nested_frame(&mut gui, Input::default(), &mut name);
    assert_eq!(
        rect_after, rect,
        "child window position retained while suppressed"
    );

    // The text cursor was retained at the end: refocus via the
    // label and Backspace removes the last character.
    nested_frame(&mut gui, press_at(label_point), &mut name);
    nested_frame(&mut gui, release_at(label_point), &mut name);
    nested_frame(
        &mut gui,
        Input::default().with_key_pressed(Key::Backspace),
        &mut name,
    );
    assert_eq!(name, "ab", "text cursor state retained while suppressed");
}

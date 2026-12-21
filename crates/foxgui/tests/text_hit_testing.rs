//! Mouse hit-testing in `text_input`: clicking or dragging must
//! place the cursor at the nearest grapheme-cluster boundary
//! (the long-standing behaviour), while measuring only
//! O(log n) text prefixes instead of every prefix.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

use foxgui::{FoxGui, Input, Key, MouseButton, Rect, Style, Vec2};

/// Proportional per-character widths, like a real font: narrow
/// `i`/`l`/space, wide `W`/`m`, normal otherwise.
fn proportional_width(text: &str, font_size: f32) -> f32 {
    text.chars()
        .map(|c| match c {
            'i' | 'l' | ' ' => 0.25,
            'W' | 'm' => 0.9,
            _ => 0.55,
        })
        .sum::<f32>()
        * font_size
}

fn frame(gui: &mut FoxGui, input: Input, text: &mut String) -> Rect {
    gui.begin_frame(input);
    let response = gui.text_input("Name", text);
    let rect = response.rect();
    let _ = gui.end_frame();
    rect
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

/// Focuses the field, moves the cursor home (so the text is not
/// scrolled), and waits out the double-click window. Returns
/// the widget rect; the field starts at `rect.min`.
fn focus_at_home(gui: &mut FoxGui, text: &mut String) -> Rect {
    let rect = frame(gui, Input::default(), text);
    let pos = Vec2::new(rect.min.x + 20.0, rect.center().y);
    frame(gui, press_at(pos), text);
    frame(gui, release_at(pos), text);
    let mut home = Input::default().with_key_pressed(Key::Home);
    home.delta_time = 0.5;
    frame(gui, home, text);
    rect
}

/// Clicks at `offset` pixels from the text start, then types a
/// marker; returns the byte index the marker landed at, which
/// is the cursor position the click chose.
fn click_cursor_index(gui: &mut FoxGui, text: &mut String, rect: Rect, offset: f32) -> usize {
    let padding_x = Style::default().frame_padding.x;
    let pos = Vec2::new(rect.min.x + padding_x + offset, rect.center().y);
    frame(gui, press_at(pos), text);
    frame(gui, release_at(pos), text);
    frame(gui, Input::default().with_text_input("|"), text);
    text.find('|').expect("marker was inserted")
}

/// The reference behaviour: linear scan over all boundaries for
/// the prefix width nearest to `offset`, ties to the earlier
/// boundary.
fn expected_boundary(
    text: &str,
    bounds: &[usize],
    offset: f32,
    width_of: impl Fn(&str) -> f32,
) -> usize {
    let mut best = 0usize;
    let mut best_dist = f32::MAX;
    for &boundary in bounds {
        let dist = (width_of(&text[..boundary]) - offset).abs();
        if dist < best_dist {
            best_dist = dist;
            best = boundary;
        }
    }
    best
}

fn ascii_bounds(text: &str) -> Vec<usize> {
    (0..=text.len()).collect()
}

#[test]
fn click_positions_match_linear_scan_ascii() {
    // Default approximation measurer: 0.6 * font_size per char,
    // 0.35 for spaces.
    let font_size = Style::default().font_size;
    let width_of = |text: &str| {
        text.chars()
            .map(|c| if c == ' ' { 0.35 } else { 0.6 } * font_size)
            .sum::<f32>()
    };
    let original = "hello world";
    let bounds = ascii_bounds(original);
    let total = width_of(original);
    let mut offset = -9.0;
    while offset <= total + 9.0 {
        let mut gui = FoxGui::new();
        let mut text = original.to_string();
        let rect = focus_at_home(&mut gui, &mut text);
        let actual = click_cursor_index(&mut gui, &mut text, rect, offset);
        let expected = expected_boundary(original, &bounds, offset, width_of);
        assert_eq!(actual, expected, "offset {offset}");
        offset += 1.3;
    }
}

#[test]
fn click_positions_match_linear_scan_proportional() {
    let font_size = Style::default().font_size;
    let original = "Wilma illi Wm";
    let bounds = ascii_bounds(original);
    let total = proportional_width(original, font_size);
    let mut offset = -9.0;
    while offset <= total + 9.0 {
        let mut gui = FoxGui::new();
        gui.set_text_measurer(|text: &str, size: f32| {
            Vec2::new(proportional_width(text, size), size * 1.2)
        });
        let mut text = original.to_string();
        let rect = focus_at_home(&mut gui, &mut text);
        let actual = click_cursor_index(&mut gui, &mut text, rect, offset);
        let expected = expected_boundary(original, &bounds, offset, |text| {
            proportional_width(text, font_size)
        });
        assert_eq!(actual, expected, "offset {offset}");
        offset += 1.1;
    }
}

#[test]
fn click_positions_respect_grapheme_clusters() {
    let font_size = Style::default().font_size;
    // Clusters: "a", flag, "b", " ", "e" + combining accent, "c".
    let pieces = ["a", "🇮🇩", "b", " ", "e\u{301}", "c"];
    let original: String = pieces.concat();
    let mut bounds = vec![0usize];
    for piece in pieces {
        bounds.push(bounds.last().copied().unwrap_or(0) + piece.len());
    }
    let total = proportional_width(&original, font_size);
    let mut offset = -9.0;
    while offset <= total + 9.0 {
        let mut gui = FoxGui::new();
        gui.set_text_measurer(|text: &str, size: f32| {
            Vec2::new(proportional_width(text, size), size * 1.2)
        });
        let mut text = original.clone();
        let rect = focus_at_home(&mut gui, &mut text);
        let actual = click_cursor_index(&mut gui, &mut text, rect, offset);
        let expected = expected_boundary(&original, &bounds, offset, |text| {
            proportional_width(text, font_size)
        });
        assert_eq!(actual, expected, "offset {offset}");
        assert!(bounds.contains(&actual), "cursor inside a cluster");
        offset += 1.7;
    }
}

#[test]
fn click_and_drag_measure_log_prefixes() {
    let calls = Arc::new(AtomicUsize::new(0));
    let counter = calls.clone();
    let mut gui = FoxGui::new();
    gui.set_text_measurer(move |text: &str, size: f32| {
        counter.fetch_add(1, Ordering::Relaxed);
        Vec2::new(proportional_width(text, size), size * 1.2)
    });
    // 504 characters.
    let mut text: String = "Wilma ".repeat(84);
    assert!(text.chars().count() > 500);
    let rect = focus_at_home(&mut gui, &mut text);
    let padding_x = Style::default().frame_padding.x;
    let y = rect.center().y;

    // Logarithmic bound: two binary searches over ~505
    // boundaries plus the handful of fixed measurements a frame
    // always makes (label, cursor prefix, line height). A
    // linear scan would need one call per boundary (~505).
    let bound = 2 * (text.len() + 1).ilog2() as usize + 10;

    calls.store(0, Ordering::Relaxed);
    let pos = Vec2::new(rect.min.x + padding_x + 60.0, y);
    frame(&mut gui, press_at(pos), &mut text);
    let click_calls = calls.load(Ordering::Relaxed);
    assert!(
        click_calls <= bound,
        "click measured {click_calls} prefixes, bound is {bound}"
    );

    // Dragging with the button held hit-tests again per frame.
    calls.store(0, Ordering::Relaxed);
    let mut drag = Input::default().with_mouse_pos(Vec2::new(pos.x + 40.0, y));
    drag.mouse_down[0] = true;
    frame(&mut gui, drag, &mut text);
    let drag_calls = calls.load(Ordering::Relaxed);
    assert!(
        drag_calls <= bound,
        "drag measured {drag_calls} prefixes, bound is {bound}"
    );
    frame(&mut gui, release_at(pos), &mut text);
}

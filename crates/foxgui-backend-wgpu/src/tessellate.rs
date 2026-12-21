//! Pure tessellation: core `DrawData` → triangle segments + text items.
//!
//! This module does not touch wgpu at all, so every
//! geometry decision (rounding, border inside the rect, butt cap,
//! effective clip, painter's order) can be unit-tested without a GPU.
//! [`crate::renderer`] only uploads the result.
//!
//! All output coordinates are **physical pixels**: the core's logical
//! coordinates are multiplied by `pixels_per_point` exactly once here, per
//! item 2 of the `docs/backend-contract.md` contract.

use foxgui::{Color, DrawCommand, DrawData, Rect, Vec2};

/// One shape vertex: physical-pixel position + float RGBA color.
///
/// Color components are already in the space the render target wants:
/// linear when the target format is sRGB, sRGB as-is when it is not
/// (contract item 3). Alpha is always straight.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Vertex {
    /// Position in physical pixels, top-left origin.
    pub pos: [f32; 2],
    /// RGBA color `0.0..=1.0`, straight alpha.
    pub color: [f32; 4],
}

/// One text command ready to hand to the text renderer.
#[derive(Debug, Clone, PartialEq)]
pub struct TextItem {
    /// Top-left of the line box in physical pixels.
    pub pos: [f32; 2],
    /// The single-line string to draw.
    pub text: String,
    /// sRGB text color (the text renderer converts per the target format).
    pub color: Color,
    /// Em size in physical pixels (logical `font_size` × DPI scale).
    pub font_size_px: f32,
    /// Effective clip in physical pixels: `[left, top, right, bottom]`.
    pub clip: [f32; 4],
}

/// One run of drawing with the same clip.
///
/// Segment order is exactly the core's painter's order; the renderer draws
/// segments one by one without reordering, including across
/// clip changes and shape/text switches (contract item 4).
#[derive(Debug, Clone, PartialEq)]
pub enum Segment {
    /// Shape triangles with one scissor.
    Shapes {
        /// Effective physical-pixel clip `[left, top, right, bottom]`.
        clip: [f32; 4],
        /// Triangle vertices (a multiple of three).
        vertices: Vec<Vertex>,
    },
    /// Consecutive texts with the same clip.
    Texts {
        /// Effective physical-pixel clip `[left, top, right, bottom]`.
        clip: [f32; 4],
        /// Text items in drawing order.
        items: Vec<TextItem>,
    },
}

impl Segment {
    /// This segment's effective clip in physical pixels.
    pub fn clip(&self) -> [f32; 4] {
        match self {
            Segment::Shapes { clip, .. } | Segment::Texts { clip, .. } => *clip,
        }
    }
}

/// Reusable scratch storage for [`build_segments_into`].
///
/// Holds the segments of the most recent frame plus pools of the
/// emptied per-segment vectors (`Vec<Vertex>`, `Vec<TextItem>`, and
/// the text `String`s inside them) and the clip stack, so a renderer
/// that tessellates every frame reuses the same allocations instead
/// of allocating fresh vectors per command and per segment. In
/// steady state (same UI shape as the previous frame)
/// `build_segments_into` performs no heap allocation at all; the
/// pools only grow when a frame needs more segments, vertices, or
/// longer texts than any previous frame.
#[derive(Debug, Default)]
pub struct SegmentScratch {
    segments: Vec<Segment>,
    spare_vertices: Vec<Vec<Vertex>>,
    spare_items: Vec<Vec<TextItem>>,
    spare_texts: Vec<String>,
    clip_stack: Vec<[f32; 4]>,
}

impl SegmentScratch {
    /// Empty scratch; allocations grow on first use and are then reused.
    pub fn new() -> Self {
        Self::default()
    }

    /// Segments built by the most recent [`build_segments_into`] call.
    pub fn segments(&self) -> &[Segment] {
        &self.segments
    }

    /// Moves the previous frame's segment vectors into the spare
    /// pools (cleared, capacity kept) so this frame can refill them.
    fn recycle(&mut self) {
        // Reverse order: the pools are stacks, so popping hands the
        // vectors back in the segments' original order and a large
        // segment gets its large vector back next frame.
        for segment in self.segments.drain(..).rev() {
            match segment {
                Segment::Shapes { mut vertices, .. } => {
                    vertices.clear();
                    self.spare_vertices.push(vertices);
                }
                Segment::Texts { mut items, .. } => {
                    for item in items.drain(..) {
                        let mut text = item.text;
                        text.clear();
                        self.spare_texts.push(text);
                    }
                    self.spare_items.push(items);
                }
            }
        }
        self.clip_stack.clear();
    }

    /// The vertex vector to append shape triangles for `clip` to:
    /// the last segment's, when it is a shapes segment with the same
    /// clip (consecutive same-clip shapes merge into one segment);
    /// otherwise a fresh segment backed by a recycled vector.
    fn shapes_out(&mut self, clip: [f32; 4]) -> &mut Vec<Vertex> {
        let merge = matches!(
            self.segments.last(),
            Some(Segment::Shapes { clip: last, .. }) if *last == clip
        );
        if !merge {
            let vertices = self.spare_vertices.pop().unwrap_or_default();
            self.segments.push(Segment::Shapes { clip, vertices });
        }
        match self.segments.last_mut() {
            Some(Segment::Shapes { vertices, .. }) => vertices,
            _ => unreachable!("just pushed or matched a shapes segment"),
        }
    }

    /// Appends one text item, merging into the last segment when it
    /// is a texts segment with the same clip. The item's string
    /// reuses a recycled allocation when one is available.
    fn push_text(&mut self, clip: [f32; 4], pos: [f32; 2], text: &str, color: Color, size: f32) {
        let mut owned = self.spare_texts.pop().unwrap_or_default();
        owned.push_str(text);
        let item = TextItem {
            pos,
            text: owned,
            color,
            font_size_px: size,
            clip,
        };
        if let Some(Segment::Texts { clip: last, items }) = self.segments.last_mut() {
            if *last == clip {
                items.push(item);
                return;
            }
        }
        let mut items = self.spare_items.pop().unwrap_or_default();
        items.push(item);
        self.segments.push(Segment::Texts { clip, items });
    }
}

/// Converts `DrawData` into ready-to-draw segments, reusing the
/// allocations in `scratch` (see [`SegmentScratch`]). The result is
/// available as `scratch.segments()` and is geometrically identical
/// to [`build_segments`]; tessellation stays a pure function of the
/// draw data — the scratch only recycles buffers.
///
/// `target_is_srgb` determines the shape-vertex color space (contract
/// item 3): `true` → linear values for `*Srgb` targets, `false` →
/// sRGB values as-is. Text color is always handed over as sRGB
/// bytes; the text renderer (glyphon) converts it itself based on the
/// same atlas/target format.
pub fn build_segments_into(
    draw_data: &DrawData,
    target_is_srgb: bool,
    scratch: &mut SegmentScratch,
) {
    scratch.recycle();
    let scale = draw_data.pixels_per_point;
    scratch.clip_stack.push([
        0.0,
        0.0,
        draw_data.window_size.x * scale,
        draw_data.window_size.y * scale,
    ]);

    let color = |c: Color| {
        if target_is_srgb {
            c.to_linear_f32_array()
        } else {
            c.to_f32_array()
        }
    };

    for command in draw_data.commands() {
        let clip = *scratch
            .clip_stack
            .last()
            .expect("initial clip always exists");
        match command {
            DrawCommand::Rect {
                rect,
                color: fill,
                rounding,
                border_width,
                border_color,
            } => {
                // Tessellate straight into the target segment. An
                // invalid rect appends nothing; the possibly empty
                // segment is dropped after the loop.
                let out = scratch.shapes_out(clip);
                tessellate_rect(
                    out,
                    *rect,
                    *rounding,
                    *border_width,
                    color(*fill),
                    color(*border_color),
                    scale,
                );
            }
            DrawCommand::Circle {
                center,
                radius,
                color: fill,
            } => {
                let out = scratch.shapes_out(clip);
                tessellate_circle(out, *center, *radius, color(*fill), scale);
            }
            DrawCommand::Line {
                from,
                to,
                color: stroke,
                width,
            } => {
                let out = scratch.shapes_out(clip);
                tessellate_line(out, *from, *to, *width, color(*stroke), scale);
            }
            DrawCommand::Text {
                pos,
                text,
                color: text_color,
                font_size,
            } => {
                if text.is_empty() || !font_size.is_finite() || *font_size <= 0.0 {
                    continue;
                }
                scratch.push_text(
                    clip,
                    [pos.x * scale, pos.y * scale],
                    text,
                    *text_color,
                    font_size * scale,
                );
            }
            DrawCommand::PushClip { rect } => {
                // The rect from the core is already the effective clip (contract item 5):
                // replace as-is, without additional intersection.
                scratch.clip_stack.push(rect_to_clip(*rect, scale));
            }
            DrawCommand::PopClip if scratch.clip_stack.len() > 1 => {
                scratch.clip_stack.pop();
            }
            DrawCommand::PopClip => {}
            // DrawCommand is #[non_exhaustive]: ignore commands this
            // backend does not know yet, do not panic (contract item 4).
            _ => {}
        }
    }
    // Drop shapes segments that received no vertices (invalid
    // commands), recycling their vectors. `retain` would drop the
    // vectors instead of returning them to the pool.
    let mut index = 0;
    while index < scratch.segments.len() {
        let empty = matches!(
            &scratch.segments[index],
            Segment::Shapes { vertices, .. } if vertices.is_empty()
        );
        if empty {
            if let Segment::Shapes { vertices, .. } = scratch.segments.remove(index) {
                scratch.spare_vertices.push(vertices);
            }
        } else {
            index += 1;
        }
    }
}

/// Converts `DrawData` into ready-to-draw segments with fresh
/// allocations. Convenience wrapper over [`build_segments_into`]
/// for tests; the per-frame renderer reuses a [`SegmentScratch`]
/// instead.
#[cfg(test)]
pub fn build_segments(draw_data: &DrawData, target_is_srgb: bool) -> Vec<Segment> {
    let mut scratch = SegmentScratch::new();
    build_segments_into(draw_data, target_is_srgb, &mut scratch);
    scratch.segments
}

fn rect_to_clip(rect: Rect, scale: f32) -> [f32; 4] {
    let max = rect.max();
    [
        rect.min.x * scale,
        rect.min.y * scale,
        max.x * scale,
        max.y * scale,
    ]
}

/// Number of segments per rounded corner. Smooth enough for typical UI
/// radii without bloating the vertex count.
const CORNER_SEGMENTS: usize = 8;

/// Perimeter points of a rounded rect (clockwise from top-left),
/// in logical coordinates. Always `4 * (CORNER_SEGMENTS + 1)` points so
/// the border ring can pair outer/inner points one-to-one. Returned
/// as a fixed-size array: tessellating a rect allocates nothing for
/// its outline.
fn rounded_rect_outline(rect: Rect, rounding: f32) -> [Vec2; 4 * (CORNER_SEGMENTS + 1)] {
    let r = sanitize_rounding(rounding, rect);
    let min = rect.min;
    let max = rect.max();
    // Arc center of each corner: top-right, bottom-right, bottom-left,
    // top-left, with their respective start angles.
    let corners = [
        (Vec2::new(max.x - r, min.y + r), -90.0_f32),
        (Vec2::new(max.x - r, max.y - r), 0.0),
        (Vec2::new(min.x + r, max.y - r), 90.0),
        (Vec2::new(min.x + r, min.y + r), 180.0),
    ];
    let mut points = [Vec2::ZERO; 4 * (CORNER_SEGMENTS + 1)];
    let mut index = 0;
    for (center, start_deg) in corners {
        for i in 0..=CORNER_SEGMENTS {
            let angle = (start_deg + 90.0 * i as f32 / CORNER_SEGMENTS as f32).to_radians();
            points[index] = Vec2::new(center.x + r * angle.cos(), center.y + r * angle.sin());
            index += 1;
        }
    }
    points
}

fn sanitize_rounding(rounding: f32, rect: Rect) -> f32 {
    if !rounding.is_finite() || rounding <= 0.0 {
        return 0.0;
    }
    rounding.min(rect.width().min(rect.height()) / 2.0)
}

fn vertex(pos: Vec2, color: [f32; 4], scale: f32) -> Vertex {
    Vertex {
        pos: [pos.x * scale, pos.y * scale],
        color,
    }
}

/// Filled rect + ring border at the inner edge (contract item 4).
fn tessellate_rect(
    out: &mut Vec<Vertex>,
    rect: Rect,
    rounding: f32,
    border_width: f32,
    fill: [f32; 4],
    border: [f32; 4],
    scale: f32,
) {
    if !(rect.width() > 0.0 && rect.height() > 0.0) {
        return; // zero/negative/NaN draws nothing
    }
    let outline = rounded_rect_outline(rect, rounding);
    // Fill: triangle fan from the center point.
    let center = rect.center();
    for i in 0..outline.len() {
        let a = outline[i];
        let b = outline[(i + 1) % outline.len()];
        out.push(vertex(center, fill, scale));
        out.push(vertex(a, fill, scale));
        out.push(vertex(b, fill, scale));
    }
    // Border: ring between the outer perimeter and the rect shrunk
    // by border_width, entirely inside the rect.
    if border_width.is_finite() && border_width > 0.0 {
        let bw = border_width.min(rect.width().min(rect.height()) / 2.0);
        let inner_rect = rect.shrink(bw);
        if inner_rect.width() > 0.0 && inner_rect.height() > 0.0 {
            let inner = rounded_rect_outline(inner_rect, sanitize_rounding(rounding, rect) - bw);
            for i in 0..outline.len() {
                let j = (i + 1) % outline.len();
                out.push(vertex(outline[i], border, scale));
                out.push(vertex(inner[i], border, scale));
                out.push(vertex(inner[j], border, scale));
                out.push(vertex(outline[i], border, scale));
                out.push(vertex(inner[j], border, scale));
                out.push(vertex(outline[j], border, scale));
            }
        } else {
            // Border swallows the whole rect: draw its perimeter as a
            // border-color fill on top of the fill.
            for i in 0..outline.len() {
                let a = outline[i];
                let b = outline[(i + 1) % outline.len()];
                out.push(vertex(center, border, scale));
                out.push(vertex(a, border, scale));
                out.push(vertex(b, border, scale));
            }
        }
    }
}

fn tessellate_circle(
    out: &mut Vec<Vertex>,
    center: Vec2,
    radius: f32,
    color: [f32; 4],
    scale: f32,
) {
    if !radius.is_finite() || radius <= 0.0 {
        return;
    }
    const SEGMENTS: usize = 32;
    for i in 0..SEGMENTS {
        let a0 = std::f32::consts::TAU * i as f32 / SEGMENTS as f32;
        let a1 = std::f32::consts::TAU * (i + 1) as f32 / SEGMENTS as f32;
        out.push(vertex(center, color, scale));
        out.push(vertex(
            Vec2::new(center.x + radius * a0.cos(), center.y + radius * a0.sin()),
            color,
            scale,
        ));
        out.push(vertex(
            Vec2::new(center.x + radius * a1.cos(), center.y + radius * a1.sin()),
            color,
            scale,
        ));
    }
}

/// Line centered on the segment with a butt cap (contract item 4):
/// a quad perpendicular to the line direction, not extending past the ends.
fn tessellate_line(
    out: &mut Vec<Vertex>,
    from: Vec2,
    to: Vec2,
    width: f32,
    color: [f32; 4],
    scale: f32,
) {
    if !width.is_finite() || width <= 0.0 {
        return;
    }
    let delta = to - from;
    let len = (delta.x * delta.x + delta.y * delta.y).sqrt();
    if !len.is_finite() || len <= 0.0 {
        return;
    }
    let half = width / 2.0;
    let normal = Vec2::new(-delta.y / len * half, delta.x / len * half);
    let corners = [from + normal, from - normal, to - normal, to + normal];
    for index in [0, 1, 2, 0, 2, 3] {
        out.push(vertex(corners[index], color, scale));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use foxgui::{DrawList, FoxGui, Input};

    fn draw_data(commands: Vec<DrawCommand>, scale: f32) -> DrawData {
        let mut gui = FoxGui::new();
        let mut input = Input::new(Vec2::new(200.0, 100.0));
        input.pixels_per_point = scale;
        gui.begin_frame(input);
        let mut data = gui.end_frame();
        data.draw_list = {
            let mut list = DrawList::new();
            for command in commands {
                list.push(command);
            }
            list
        };
        data
    }

    fn rect_command() -> DrawCommand {
        DrawCommand::Rect {
            rect: Rect::from_xywh(10.0, 10.0, 40.0, 20.0),
            color: Color::rgb(255, 0, 0),
            rounding: 4.0,
            border_width: 2.0,
            border_color: Color::rgb(0, 0, 255),
        }
    }

    #[test]
    fn rect_fill_and_border_stay_inside_rect() {
        let segments = build_segments(&draw_data(vec![rect_command()], 1.0), false);
        assert_eq!(segments.len(), 1);
        let Segment::Shapes { vertices, .. } = &segments[0] else {
            panic!("expected a shapes segment");
        };
        assert!(!vertices.is_empty());
        assert_eq!(vertices.len() % 3, 0);
        for v in vertices {
            assert!(
                v.pos[0] >= 10.0 && v.pos[0] <= 50.0,
                "x outside rect: {:?}",
                v.pos
            );
            assert!(
                v.pos[1] >= 10.0 && v.pos[1] <= 30.0,
                "y outside rect: {:?}",
                v.pos
            );
        }
        // There is a red fill vertex and a blue border vertex.
        assert!(vertices.iter().any(|v| v.color[0] == 1.0));
        assert!(vertices.iter().any(|v| v.color[2] == 1.0));
    }

    #[test]
    fn scale_applied_exactly_once() {
        let segments = build_segments(&draw_data(vec![rect_command()], 2.0), false);
        let Segment::Shapes { clip, vertices } = &segments[0] else {
            panic!("expected a shapes segment");
        };
        assert_eq!(*clip, [0.0, 0.0, 400.0, 200.0]);
        let max_x = vertices.iter().map(|v| v.pos[0]).fold(0.0, f32::max);
        assert_eq!(max_x, 100.0); // (10+40) logical × 2, not × 4
    }

    #[test]
    fn srgb_target_gets_linear_color() {
        let segments = build_segments(&draw_data(vec![rect_command()], 1.0), true);
        let Segment::Shapes { vertices, .. } = &segments[0] else {
            panic!("expected a shapes segment");
        };
        // Pure red 255 stays 1.0 in linear; so does the blue border.
        // A mid color distinguishes them: use gray.
        let gray = DrawCommand::Circle {
            center: Vec2::new(50.0, 50.0),
            radius: 5.0,
            color: Color::rgb(128, 128, 128),
        };
        let linear = build_segments(&draw_data(vec![gray.clone()], 1.0), true);
        let srgb = build_segments(&draw_data(vec![gray], 1.0), false);
        let get = |s: &[Segment]| match &s[0] {
            Segment::Shapes { vertices, .. } => vertices[0].color[0],
            _ => panic!("expected a shapes segment"),
        };
        assert!((get(&srgb) - 128.0 / 255.0).abs() < 1e-6);
        assert!(get(&linear) < get(&srgb) - 0.2, "linear must be darker");
        let _ = vertices;
    }

    #[test]
    fn clip_stack_and_painter_order_preserved() {
        let text = |s: &str| DrawCommand::Text {
            pos: Vec2::new(5.0, 5.0),
            text: s.to_string(),
            color: Color::WHITE,
            font_size: 16.0,
        };
        let segments = build_segments(
            &draw_data(
                vec![
                    rect_command(),
                    text("a"),
                    DrawCommand::PushClip {
                        rect: Rect::from_xywh(0.0, 0.0, 50.0, 50.0),
                    },
                    rect_command(),
                    text("b"),
                    DrawCommand::PopClip,
                    text("c"),
                ],
                1.0,
            ),
            false,
        );
        // Shapes, text, shapes(clip), text(clip), text: not merged
        // across clip/text and the order does not change.
        assert_eq!(segments.len(), 5);
        assert!(matches!(segments[0], Segment::Shapes { .. }));
        assert!(matches!(segments[1], Segment::Texts { .. }));
        assert_eq!(segments[2].clip(), [0.0, 0.0, 50.0, 50.0]);
        assert_eq!(segments[3].clip(), [0.0, 0.0, 50.0, 50.0]);
        assert_eq!(segments[4].clip(), [0.0, 0.0, 200.0, 100.0]);
    }

    #[test]
    fn line_butt_cap_does_not_extend() {
        let line = DrawCommand::Line {
            from: Vec2::new(10.0, 10.0),
            to: Vec2::new(30.0, 10.0),
            color: Color::WHITE,
            width: 4.0,
        };
        let segments = build_segments(&draw_data(vec![line], 1.0), false);
        let Segment::Shapes { vertices, .. } = &segments[0] else {
            panic!("expected a shapes segment");
        };
        assert_eq!(vertices.len(), 6);
        for v in vertices {
            assert!(v.pos[0] >= 10.0 && v.pos[0] <= 30.0);
            assert!(v.pos[1] >= 8.0 && v.pos[1] <= 12.0);
        }
    }

    #[test]
    fn bordered_rect_has_324_vertices() {
        // 36 outline points: fill fan 36*3 + border ring 36*6.
        // This is the vertex count behind the renderer's
        // serialization-allocation measurements.
        let segments = build_segments(&draw_data(vec![rect_command()], 1.0), false);
        let Segment::Shapes { vertices, .. } = &segments[0] else {
            panic!("expected a shapes segment");
        };
        assert_eq!(vertices.len(), 324);
    }

    #[test]
    fn scratch_reuse_is_identical_and_keeps_capacity() {
        let commands = || {
            vec![
                rect_command(),
                DrawCommand::Text {
                    pos: Vec2::new(5.0, 5.0),
                    text: "label".to_string(),
                    color: Color::WHITE,
                    font_size: 16.0,
                },
                DrawCommand::PushClip {
                    rect: Rect::from_xywh(0.0, 0.0, 50.0, 50.0),
                },
                DrawCommand::Circle {
                    center: Vec2::new(20.0, 20.0),
                    radius: 6.0,
                    color: Color::WHITE,
                },
                DrawCommand::PopClip,
                DrawCommand::Line {
                    from: Vec2::new(0.0, 0.0),
                    to: Vec2::new(30.0, 10.0),
                    color: Color::WHITE,
                    width: 2.0,
                },
            ]
        };
        let data = draw_data(commands(), 2.0);
        let fresh = build_segments(&data, true);

        let mut scratch = SegmentScratch::new();
        build_segments_into(&data, true, &mut scratch);
        assert_eq!(scratch.segments(), fresh.as_slice());
        let capacities: Vec<usize> = scratch
            .segments()
            .iter()
            .map(|segment| match segment {
                Segment::Shapes { vertices, .. } => vertices.capacity(),
                Segment::Texts { items, .. } => items.capacity(),
            })
            .collect();
        let segment_capacity = scratch.segments.capacity();

        // Second frame with the same shape: identical geometry and
        // no vector had to grow — the allocations were recycled.
        build_segments_into(&data, true, &mut scratch);
        assert_eq!(scratch.segments(), fresh.as_slice());
        assert_eq!(scratch.segments.capacity(), segment_capacity);
        for (segment, capacity) in scratch.segments().iter().zip(&capacities) {
            let now = match segment {
                Segment::Shapes { vertices, .. } => vertices.capacity(),
                Segment::Texts { items, .. } => items.capacity(),
            };
            assert_eq!(now, *capacity);
        }

        // A different frame through the same scratch still matches a
        // fresh build exactly (no stale vertices or texts leak).
        let other = draw_data(vec![rect_command()], 1.0);
        build_segments_into(&other, false, &mut scratch);
        assert_eq!(scratch.segments(), build_segments(&other, false).as_slice());
    }

    #[test]
    fn invalid_commands_draw_nothing() {
        let segments = build_segments(
            &draw_data(
                vec![
                    DrawCommand::Rect {
                        rect: Rect::from_xywh(0.0, 0.0, 0.0, 10.0),
                        color: Color::WHITE,
                        rounding: f32::NAN,
                        border_width: f32::NAN,
                        border_color: Color::WHITE,
                    },
                    DrawCommand::Circle {
                        center: Vec2::ZERO,
                        radius: -1.0,
                        color: Color::WHITE,
                    },
                    DrawCommand::Line {
                        from: Vec2::ZERO,
                        to: Vec2::ZERO,
                        color: Color::WHITE,
                        width: 2.0,
                    },
                    DrawCommand::Text {
                        pos: Vec2::ZERO,
                        text: String::new(),
                        color: Color::WHITE,
                        font_size: 16.0,
                    },
                ],
                1.0,
            ),
            false,
        );
        assert!(segments.is_empty());
    }
}

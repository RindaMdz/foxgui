//! wgpu renderer for the core `DrawData`.
//!
//! Follows the `docs/backend-contract.md` contract:
//! - logical geometry is multiplied by `pixels_per_point` exactly once
//!   (in [`crate::tessellate`]);
//! - painter's order is preserved exactly, including across clips
//!   and shape/text switches — each segment is drawn in its own render
//!   pass, submitted in order;
//! - the effective clip becomes the scissor rect as-is (clamped to the
//!   framebuffer);
//! - colors: `*Srgb` targets receive linear values and blending
//!   happens in linear space (the format encodes back to sRGB
//!   when writing), non-sRGB targets receive sRGB values as-is.
//!   There is no double gamma conversion on either path.
//!
//! Text is drawn by glyphon (cosmic-text, system fonts) into an atlas whose
//! format matches the target, so glyphon applies the same
//! sRGB conversion as the shape path.

use crate::tessellate::{build_segments, Segment, TextItem, Vertex};
use crate::text::{shape_buffer, CosmicTextMeasurer, FontConfig, SharedFontSystem};
use foxgui::{Color, DrawData};

const SHADER: &str = r#"
struct Viewport {
    size: vec2<f32>,
    _pad: vec2<f32>,
};

@group(0) @binding(0) var<uniform> viewport: Viewport;

struct VertexInput {
    @location(0) pos: vec2<f32>,
    @location(1) color: vec4<f32>,
};

struct VertexOutput {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) color: vec4<f32>,
};

@vertex
fn vs_main(input: VertexInput) -> VertexOutput {
    var output: VertexOutput;
    // Physical pixels (top-left origin) -> clip space.
    let ndc = vec2<f32>(
        input.pos.x / viewport.size.x * 2.0 - 1.0,
        1.0 - input.pos.y / viewport.size.y * 2.0,
    );
    output.clip_pos = vec4<f32>(ndc, 0.0, 1.0);
    output.color = input.color;
    return output;
}

@fragment
fn fs_main(input: VertexOutput) -> @location(0) vec4<f32> {
    return input.color;
}
"#;

/// FoxGui renderer on top of wgpu.
///
/// Created once for one target format (usually the surface format);
/// call [`WgpuRenderer::render`] every frame with the `DrawData`
/// returned by `FoxGui::end_frame`.
pub struct WgpuRenderer {
    format: wgpu::TextureFormat,
    pipeline: wgpu::RenderPipeline,
    viewport_buffer: wgpu::Buffer,
    bind_group: wgpu::BindGroup,
    fonts: SharedFontSystem,
    font_config: FontConfig,
    swash_cache: glyphon::SwashCache,
    viewport: glyphon::Viewport,
    atlas: glyphon::TextAtlas,
    text_renderer: glyphon::TextRenderer,
}

impl WgpuRenderer {
    /// Creates a renderer for a target with format `format`.
    ///
    /// Pick an sRGB format from the surface when available (e.g.
    /// `Bgra8UnormSrgb`) so blending happens in linear space;
    /// non-sRGB formats are also supported, with sRGB-space blending.
    pub fn new(device: &wgpu::Device, queue: &wgpu::Queue, format: wgpu::TextureFormat) -> Self {
        Self::with_text(
            device,
            queue,
            format,
            SharedFontSystem::new(),
            FontConfig::default(),
        )
    }

    /// Creates a renderer with a shared font system and a specific
    /// font choice.
    ///
    /// Give the same [`SharedFontSystem`] to the
    /// [`CosmicTextMeasurer`] installed into the core (or take the
    /// measurer from [`WgpuRenderer::text_measurer`]) so that
    /// layout measurement and glyph drawing use exactly the same font and
    /// shaping.
    pub fn with_text(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        format: wgpu::TextureFormat,
        fonts: SharedFontSystem,
        font_config: FontConfig,
    ) -> Self {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("foxgui shapes"),
            source: wgpu::ShaderSource::Wgsl(SHADER.into()),
        });
        let viewport_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("foxgui viewport"),
            size: 16,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let bind_group_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("foxgui viewport layout"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("foxgui viewport bind group"),
            layout: &bind_group_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: viewport_buffer.as_entire_binding(),
            }],
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("foxgui shapes layout"),
            bind_group_layouts: &[Some(&bind_group_layout)],
            immediate_size: 0,
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("foxgui shapes pipeline"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_main"),
                compilation_options: Default::default(),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: std::mem::size_of::<Vertex>() as u64,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &[
                        wgpu::VertexAttribute {
                            format: wgpu::VertexFormat::Float32x2,
                            offset: 0,
                            shader_location: 0,
                        },
                        wgpu::VertexAttribute {
                            format: wgpu::VertexFormat::Float32x4,
                            offset: 8,
                            shader_location: 1,
                        },
                    ],
                })],
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_main"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    // Standard src-alpha blending, straight alpha
                    // (contract item 3).
                    blend: Some(wgpu::BlendState {
                        color: wgpu::BlendComponent {
                            src_factor: wgpu::BlendFactor::SrcAlpha,
                            dst_factor: wgpu::BlendFactor::OneMinusSrcAlpha,
                            operation: wgpu::BlendOperation::Add,
                        },
                        alpha: wgpu::BlendComponent {
                            src_factor: wgpu::BlendFactor::One,
                            dst_factor: wgpu::BlendFactor::OneMinusSrcAlpha,
                            operation: wgpu::BlendOperation::Add,
                        },
                    }),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                cull_mode: None,
                ..Default::default()
            },
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        });

        let swash_cache = glyphon::SwashCache::new();
        let cache = glyphon::Cache::new(device);
        let viewport = glyphon::Viewport::new(device, &cache);
        let mut atlas = glyphon::TextAtlas::new(device, queue, &cache, format);
        let text_renderer =
            glyphon::TextRenderer::new(&mut atlas, device, wgpu::MultisampleState::default(), None);

        Self {
            format,
            pipeline,
            viewport_buffer,
            bind_group,
            fonts,
            font_config,
            swash_cache,
            viewport,
            atlas,
            text_renderer,
        }
    }

    /// This renderer's target format.
    pub fn format(&self) -> wgpu::TextureFormat {
        self.format
    }

    /// Text measurer that shares this renderer's font system and font
    /// choice. Install it into the core with
    /// `gui.set_text_measurer(renderer.text_measurer())` before the
    /// first frame so layout uses the same metrics as what gets
    /// drawn. The [`crate::run`] runner does this automatically.
    pub fn text_measurer(&self) -> CosmicTextMeasurer {
        self.fonts.measurer(self.font_config.clone())
    }

    /// Whether there are system fonts the renderer and its measurer
    /// can use. `false` means measurement falls back to the core
    /// approximation and text may not be drawn.
    pub fn has_system_fonts(&self) -> bool {
        self.fonts.has_fonts()
    }

    /// Draws one frame of `draw_data` into `view` with physical size
    /// `target_size`, clearing the target with `clear_color`
    /// first.
    ///
    /// Shape/text segments are submitted in order in separate render
    /// passes so painter's order and clipping match the core list exactly;
    /// the first pass clears, later ones load the previous contents.
    pub fn render(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        view: &wgpu::TextureView,
        target_size: (u32, u32),
        draw_data: &DrawData,
        clear_color: Color,
    ) {
        let (width, height) = (target_size.0.max(1), target_size.1.max(1));
        let segments = build_segments(draw_data, self.format.is_srgb());

        let viewport_data = [width as f32, height as f32, 0.0, 0.0];
        queue.write_buffer(
            &self.viewport_buffer,
            0,
            &f32_slice_to_bytes(&viewport_data),
        );
        self.viewport
            .update(queue, glyphon::Resolution { width, height });

        let clear = if self.format.is_srgb() {
            clear_color.to_linear_f32_array()
        } else {
            clear_color.to_f32_array()
        };

        if segments.is_empty() {
            // Still clear the target even when there is nothing to draw.
            self.submit_pass(device, queue, view, Some(clear), None, |_| {});
            return;
        }

        for (index, segment) in segments.iter().enumerate() {
            let load_clear = if index == 0 { Some(clear) } else { None };
            if clip_is_empty(segment.clip(), width, height) {
                // Nothing visible; the pass is only for the initial clear.
                if load_clear.is_some() {
                    self.submit_pass(device, queue, view, load_clear, None, |_| {});
                }
                continue;
            }
            let scissor = scissor_rect(segment.clip(), width, height);
            match segment {
                Segment::Shapes { vertices, .. } => {
                    let buffer = create_vertex_buffer(device, queue, vertices);
                    let count = vertices.len() as u32;
                    self.submit_pass(device, queue, view, load_clear, scissor, |pass| {
                        pass.set_pipeline(&self.pipeline);
                        pass.set_bind_group(0, &self.bind_group, &[]);
                        pass.set_vertex_buffer(0, buffer.slice(..));
                        pass.draw(0..count, 0..1);
                    });
                }
                Segment::Texts { items, .. } => {
                    self.render_texts(device, queue, view, load_clear, scissor, items);
                }
            }
        }
        self.atlas.trim();
    }

    fn render_texts(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        view: &wgpu::TextureView,
        load_clear: Option<[f32; 4]>,
        scissor: Option<(u32, u32, u32, u32)>,
        items: &[TextItem],
    ) {
        // Per-item cosmic-text buffers via the same shaping helper
        // as the measurer (crate::text::shape_buffer): em metric =
        // physical font_size, line height = physical font_size *
        // LINE_HEIGHT_SCALE, unbounded width (the core does not
        // wrap). One FontSystem lock for shaping + prepare of this
        // segment.
        let mut font_system = self.fonts.lock();
        let mut buffers: Vec<glyphon::Buffer> = Vec::with_capacity(items.len());
        for item in items {
            buffers.push(shape_buffer(
                &mut font_system,
                &item.text,
                item.font_size_px,
                &self.font_config,
            ));
        }
        let areas: Vec<glyphon::TextArea<'_>> = items
            .iter()
            .zip(buffers.iter())
            .map(|(item, buffer)| glyphon::TextArea {
                buffer,
                left: item.pos[0],
                top: item.pos[1],
                scale: 1.0,
                bounds: glyphon::TextBounds {
                    left: item.clip[0].floor() as i32,
                    top: item.clip[1].floor() as i32,
                    right: item.clip[2].ceil() as i32,
                    bottom: item.clip[3].ceil() as i32,
                },
                default_color: glyphon::Color::rgba(
                    item.color.r,
                    item.color.g,
                    item.color.b,
                    item.color.a,
                ),
                custom_glyphs: &[],
            })
            .collect();
        if self
            .text_renderer
            .prepare(
                device,
                queue,
                &mut font_system,
                &mut self.atlas,
                &self.viewport,
                areas,
                &mut self.swash_cache,
            )
            .is_err()
        {
            // Atlas full etc.: skip this text segment rather than
            // panic — the contract requires the backend not to panic over
            // text. Later segments are still drawn; the initial clear
            // still happens if this is the first segment.
            if load_clear.is_some() {
                self.submit_pass(device, queue, view, load_clear, None, |_| {});
            }
            return;
        }
        // glyphon applies scissoring via each TextArea's bounds;
        // the pass scissor is still set for consistency with shapes.
        let text_renderer = &self.text_renderer;
        let atlas = &self.atlas;
        let viewport = &self.viewport;
        self.submit_pass(device, queue, view, load_clear, scissor, |pass| {
            let _ = text_renderer.render(atlas, viewport, pass);
        });
    }

    fn submit_pass(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        view: &wgpu::TextureView,
        load_clear: Option<[f32; 4]>,
        scissor: Option<(u32, u32, u32, u32)>,
        draw: impl FnOnce(&mut wgpu::RenderPass<'_>),
    ) {
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("foxgui frame"),
        });
        {
            let load = match load_clear {
                Some([r, g, b, a]) => wgpu::LoadOp::Clear(wgpu::Color {
                    r: f64::from(r),
                    g: f64::from(g),
                    b: f64::from(b),
                    a: f64::from(a),
                }),
                None => wgpu::LoadOp::Load,
            };
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("foxgui pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load,
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            if let Some((x, y, w, h)) = scissor {
                pass.set_scissor_rect(x, y, w, h);
            }
            draw(&mut pass);
        }
        queue.submit(std::iter::once(encoder.finish()));
    }
}

/// Physical clip `[left, top, right, bottom]` → wgpu scissor
/// clamped to the framebuffer (contract item 5). `None` means the clip
/// is empty in the framebuffer; the caller skips drawing that segment.
fn scissor_rect(clip: [f32; 4], width: u32, height: u32) -> Option<(u32, u32, u32, u32)> {
    let x0 = clip[0].floor().clamp(0.0, width as f32) as u32;
    let y0 = clip[1].floor().clamp(0.0, height as f32) as u32;
    let x1 = clip[2].ceil().clamp(0.0, width as f32) as u32;
    let y1 = clip[3].ceil().clamp(0.0, height as f32) as u32;
    if x1 <= x0 || y1 <= y0 {
        return None;
    }
    Some((x0, y0, x1 - x0, y1 - y0))
}

/// Whether a physical clip leaves no visible area in the framebuffer.
fn clip_is_empty(clip: [f32; 4], width: u32, height: u32) -> bool {
    scissor_rect(clip, width, height).is_none()
}

fn f32_slice_to_bytes(values: &[f32]) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(values.len() * 4);
    for value in values {
        bytes.extend_from_slice(&value.to_ne_bytes());
    }
    bytes
}

fn create_vertex_buffer(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    vertices: &[Vertex],
) -> wgpu::Buffer {
    let mut bytes = Vec::with_capacity(std::mem::size_of_val(vertices));
    for vertex in vertices {
        bytes.extend_from_slice(&f32_slice_to_bytes(&vertex.pos));
        bytes.extend_from_slice(&f32_slice_to_bytes(&vertex.color));
    }
    let buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("foxgui vertices"),
        size: bytes.len() as u64,
        usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    queue.write_buffer(&buffer, 0, &bytes);
    buffer
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scissor_clamps_to_framebuffer() {
        assert_eq!(
            scissor_rect([-10.0, -5.0, 500.0, 300.0], 200, 100),
            Some((0, 0, 200, 100))
        );
        assert_eq!(
            scissor_rect([10.2, 10.8, 50.1, 40.9], 200, 100),
            Some((10, 10, 41, 31))
        );
    }

    #[test]
    fn empty_clip_detected() {
        assert!(clip_is_empty([10.0, 10.0, 10.0, 50.0], 200, 100));
        assert!(clip_is_empty([300.0, 0.0, 400.0, 50.0], 200, 100));
        assert!(!clip_is_empty([0.0, 0.0, 10.0, 10.0], 200, 100));
    }
}

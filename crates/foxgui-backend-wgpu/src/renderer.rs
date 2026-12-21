//! wgpu renderer for the core `DrawData`.
//!
//! Follows the `docs/backend-contract.md` contract:
//! - logical geometry is multiplied by `pixels_per_point` exactly once
//!   (in [`crate::tessellate`]);
//! - painter's order is preserved exactly, including across clips
//!   and shape/text switches — each segment is drawn in its own render
//!   pass, recorded in order into one command encoder and submitted
//!   once per frame;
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
//!
//! Per-frame work reuses persistent resources instead of allocating:
//! tessellation scratch ([`crate::tessellate::SegmentScratch`]), one
//! reusable CPU byte buffer for vertex serialization, one persistent
//! GPU vertex buffer that only grows, a pool of glyphon text
//! renderers (one per text segment, see `render`), and a bounded
//! cache of shaped text buffers so unchanged text is not re-shaped
//! every frame. In steady state a frame creates no GPU buffers,
//! records one command encoder, and submits once.

use crate::tessellate::{build_segments_into, Segment, SegmentScratch, TextItem, Vertex};
use crate::text::{shape_buffer, CosmicTextMeasurer, FontConfig, SharedFontSystem};
use foxgui::{Color, DrawData};
use std::collections::HashMap;
use std::hash::{Hash, Hasher};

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

/// Smallest persistent vertex-buffer capacity, in bytes. The buffer
/// doubles from here as frames need more room and never shrinks.
const MIN_VERTEX_CAPACITY: u64 = 4096;

/// Limit on shaped-text cache entries. The same UI text is drawn
/// every frame (labels, buttons, slider values); the cache keeps the
/// frame loop from re-shaping it. When a frame starts with more
/// entries than this, the cache is cleared all at once — the same
/// simple policy as the measurement cache in [`crate::text`], and
/// enough for the immediate-mode pattern whose set of active texts
/// is small. Clearing only at frame start guarantees no entry is
/// evicted while a frame still needs it; the cache is therefore
/// bounded by this limit plus one frame's unique texts.
const SHAPED_TEXT_CACHE_CAPACITY: usize = 512;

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
    /// Pool of glyphon text renderers, one per text segment in the
    /// frame. A single `TextRenderer` owns one internal vertex
    /// buffer that each `prepare` overwrites, so preparing several
    /// text segments before one submit requires one renderer per
    /// segment; the pool grows to the largest segment count seen
    /// and is then reused every frame.
    text_renderers: Vec<glyphon::TextRenderer>,
    /// Shaped text buffers by (text, physical size, family).
    text_cache: ShapedTextCache,
    /// Tessellation scratch reused across frames.
    scratch: SegmentScratch,
    /// Serialized shape vertices for the whole frame, reused.
    vertex_bytes: Vec<u8>,
    /// Per segment: `(byte offset, vertex count)` into
    /// `vertex_bytes` for shapes segments, `None` for text segments.
    shape_ranges: Vec<Option<(u64, u32)>>,
    /// Per segment: pool index of the text renderer prepared for it,
    /// or `None` for shape segments, clipped-away text, and text
    /// whose `prepare` failed.
    text_slots: Vec<Option<usize>>,
    /// Persistent GPU vertex buffer for all shape segments of a
    /// frame; created on first use and recreated only to grow.
    vertex_buffer: Option<wgpu::Buffer>,
    /// Capacity of `vertex_buffer` in bytes (0 before first use).
    vertex_capacity: u64,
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
        let atlas = glyphon::TextAtlas::new(device, queue, &cache, format);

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
            text_renderers: Vec::new(),
            text_cache: ShapedTextCache::new(SHAPED_TEXT_CACHE_CAPACITY),
            scratch: SegmentScratch::new(),
            vertex_bytes: Vec::new(),
            shape_ranges: Vec::new(),
            text_slots: Vec::new(),
            vertex_buffer: None,
            vertex_capacity: 0,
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
    /// Shape/text segments are drawn in order in separate render
    /// passes so painter's order and clipping match the core list
    /// exactly; the first pass clears, later ones load the previous
    /// contents. All passes are recorded into a single command
    /// encoder and submitted once.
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
        build_segments_into(draw_data, self.format.is_srgb(), &mut self.scratch);
        self.text_cache.evict_if_over_capacity();

        // Serialize every shape segment into the one reusable byte
        // buffer, remembering each segment's range for its draw.
        self.vertex_bytes.clear();
        self.shape_ranges.clear();
        for segment in self.scratch.segments() {
            match segment {
                Segment::Shapes { vertices, .. } => {
                    let offset = self.vertex_bytes.len() as u64;
                    write_vertex_bytes(vertices, &mut self.vertex_bytes);
                    self.shape_ranges
                        .push(Some((offset, vertices.len() as u32)));
                }
                Segment::Texts { .. } => self.shape_ranges.push(None),
            }
        }

        queue.write_buffer(&self.viewport_buffer, 0, &viewport_bytes(width, height));
        self.viewport
            .update(queue, glyphon::Resolution { width, height });

        // Upload shape vertices into the persistent GPU buffer,
        // recreating it only when the frame outgrows its capacity.
        // There is no index buffer: shapes are plain triangle lists.
        if !self.vertex_bytes.is_empty() {
            if let Some(capacity) =
                grown_capacity(self.vertex_capacity, self.vertex_bytes.len() as u64)
            {
                self.vertex_buffer = Some(device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some("foxgui vertices"),
                    size: capacity,
                    usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                    mapped_at_creation: false,
                }));
                self.vertex_capacity = capacity;
            }
            let buffer = self
                .vertex_buffer
                .as_ref()
                .expect("vertex buffer exists when there are vertices");
            queue.write_buffer(buffer, 0, &self.vertex_bytes);
        }

        self.prepare_texts(device, queue, width, height);

        let clear = if self.format.is_srgb() {
            clear_color.to_linear_f32_array()
        } else {
            clear_color.to_f32_array()
        };

        // One encoder, one pass per visible segment in painter's
        // order, one submit. The clear rides on the first recorded
        // pass; if nothing is visible, a clear-only pass is recorded
        // so the target is still cleared.
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("foxgui frame"),
        });
        let mut cleared = false;
        for (index, segment) in self.scratch.segments().iter().enumerate() {
            let Some(scissor) = scissor_rect(segment.clip(), width, height) else {
                continue;
            };
            let load_clear = if cleared { None } else { Some(clear) };
            match segment {
                Segment::Shapes { .. } => {
                    let Some((offset, count)) = self.shape_ranges[index] else {
                        continue;
                    };
                    if count == 0 {
                        continue;
                    }
                    let buffer = self
                        .vertex_buffer
                        .as_ref()
                        .expect("vertex buffer exists when there are vertices");
                    let end = offset + u64::from(count) * std::mem::size_of::<Vertex>() as u64;
                    let mut pass = begin_pass(&mut encoder, view, load_clear, Some(scissor));
                    pass.set_pipeline(&self.pipeline);
                    pass.set_bind_group(0, &self.bind_group, &[]);
                    pass.set_vertex_buffer(0, buffer.slice(offset..end));
                    pass.draw(0..count, 0..1);
                }
                Segment::Texts { .. } => {
                    let Some(slot) = self.text_slots[index] else {
                        continue;
                    };
                    let mut pass = begin_pass(&mut encoder, view, load_clear, Some(scissor));
                    // glyphon applies scissoring via each TextArea's
                    // bounds; the pass scissor is still set for
                    // consistency with shapes.
                    let _ =
                        self.text_renderers[slot].render(&self.atlas, &self.viewport, &mut pass);
                }
            }
            cleared = true;
        }
        if !cleared {
            let _pass = begin_pass(&mut encoder, view, Some(clear), None);
        }
        queue.submit(std::iter::once(encoder.finish()));
        self.atlas.trim();
    }

    /// Shapes (or reuses from the cache) and prepares every visible
    /// text segment, filling `text_slots`. All prepares happen
    /// before any pass is recorded: each pool renderer owns its
    /// internal vertex buffer, and the atlas bind group must be in
    /// its final state (preparing may grow the atlas) before text
    /// passes reference it.
    fn prepare_texts(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        width: u32,
        height: u32,
    ) {
        self.text_slots.clear();
        self.text_slots.resize(self.scratch.segments().len(), None);

        // Assign one pool renderer per visible text segment.
        let mut next_slot = 0;
        for (index, segment) in self.scratch.segments().iter().enumerate() {
            if matches!(segment, Segment::Texts { .. })
                && scissor_rect(segment.clip(), width, height).is_some()
            {
                self.text_slots[index] = Some(next_slot);
                next_slot += 1;
            }
        }
        while self.text_renderers.len() < next_slot {
            let renderer = glyphon::TextRenderer::new(
                &mut self.atlas,
                device,
                wgpu::MultisampleState::default(),
                None,
            );
            self.text_renderers.push(renderer);
        }
        if next_slot == 0 {
            return;
        }

        // One FontSystem lock for shaping + prepare of the whole
        // frame. Per-item buffers come from the shaped-text cache
        // via the same shaping helper as the measurer
        // (crate::text::shape_buffer): em metric = physical
        // font_size, line height = physical font_size *
        // LINE_HEIGHT_SCALE, unbounded width (the core does not
        // wrap). Position, clip, and color are per-area parameters,
        // not part of the shaped buffer, so a cached buffer is
        // valid wherever the same text is drawn at the same size.
        let mut font_system = self.fonts.lock();
        for (index, segment) in self.scratch.segments().iter().enumerate() {
            let Segment::Texts { items, .. } = segment else {
                continue;
            };
            let Some(slot) = self.text_slots[index] else {
                continue;
            };
            for item in items {
                self.text_cache
                    .ensure(&mut font_system, item, &self.font_config);
            }
            let areas = items.iter().filter_map(|item| {
                self.text_cache
                    .get(item, &self.font_config)
                    .map(|buffer| glyphon::TextArea {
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
            });
            if self.text_renderers[slot]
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
                // Atlas full etc.: skip this text segment rather
                // than panic — the contract requires the backend not
                // to panic over text. Other segments are still
                // drawn, and the clear still happens on the first
                // recorded pass.
                self.text_slots[index] = None;
            }
        }
    }
}

/// Begins one render pass on `view`: clearing with `load_clear` when
/// given, loading previous contents otherwise, with an optional
/// scissor rect.
fn begin_pass<'a>(
    encoder: &'a mut wgpu::CommandEncoder,
    view: &'a wgpu::TextureView,
    load_clear: Option<[f32; 4]>,
    scissor: Option<(u32, u32, u32, u32)>,
) -> wgpu::RenderPass<'a> {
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
    pass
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

/// Capacity for the persistent vertex buffer when it must hold
/// `needed` bytes: `None` when the current capacity already fits
/// (no new GPU buffer), otherwise the doubled capacity (at least
/// [`MIN_VERTEX_CAPACITY`]) that fits.
fn grown_capacity(current: u64, needed: u64) -> Option<u64> {
    if needed <= current {
        return None;
    }
    let mut capacity = current.max(MIN_VERTEX_CAPACITY);
    while capacity < needed {
        capacity *= 2;
    }
    Some(capacity)
}

/// Viewport uniform contents (`size` + padding) as stack bytes —
/// no allocation for a 16-byte uniform upload.
fn viewport_bytes(width: u32, height: u32) -> [u8; 16] {
    let mut bytes = [0u8; 16];
    bytes[0..4].copy_from_slice(&(width as f32).to_ne_bytes());
    bytes[4..8].copy_from_slice(&(height as f32).to_ne_bytes());
    bytes
}

/// Appends `vertices` to `out` in the pipeline's vertex layout
/// (position `Float32x2` at offset 0, color `Float32x4` at offset 8,
/// stride 24). Writes straight into the caller's reusable buffer:
/// the only possible allocation is `out` growing, never a
/// per-vertex temporary.
fn write_vertex_bytes(vertices: &[Vertex], out: &mut Vec<u8>) {
    out.reserve(std::mem::size_of_val(vertices));
    for vertex in vertices {
        for value in vertex.pos.iter().chain(vertex.color.iter()) {
            out.extend_from_slice(&value.to_ne_bytes());
        }
    }
}

/// One shaped text buffer with the key it was shaped for.
struct CachedText {
    text: String,
    size_bits: u32,
    family: Option<String>,
    buffer: glyphon::Buffer,
}

/// Bounded cache of shaped [`glyphon::Buffer`]s keyed by
/// (text, physical font size, family) — everything
/// [`shape_buffer`] depends on besides the font system itself,
/// which is fixed for the renderer's lifetime. Unchanged text is
/// shaped once and then reused every frame; only glyphon's
/// per-frame `prepare` (atlas placement + vertex upload) still
/// runs, because glyphon exposes no way to retain prepared glyph
/// vertices across frames.
///
/// Entries are bucketed by a 64-bit hash of the key so lookups need
/// no owned key allocation; equality is always verified against the
/// stored key, so a hash collision can only cost a linear scan of
/// its bucket, never a wrong buffer.
struct ShapedTextCache {
    buckets: HashMap<u64, Vec<CachedText>>,
    len: usize,
    capacity: usize,
    // Diagnostics read by tests; kept in all builds so the counts
    // stay truthful if a public accessor is added later.
    #[cfg_attr(not(test), allow(dead_code))]
    hits: u64,
    #[cfg_attr(not(test), allow(dead_code))]
    misses: u64,
}

impl ShapedTextCache {
    fn new(capacity: usize) -> Self {
        Self {
            buckets: HashMap::new(),
            len: 0,
            capacity,
            hits: 0,
            misses: 0,
        }
    }

    fn key_hash(text: &str, size_bits: u32, family: Option<&str>) -> u64 {
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        text.hash(&mut hasher);
        size_bits.hash(&mut hasher);
        family.hash(&mut hasher);
        hasher.finish()
    }

    /// The cached buffer for `item`, if it was shaped before.
    fn get(&self, item: &TextItem, config: &FontConfig) -> Option<&glyphon::Buffer> {
        let size_bits = item.font_size_px.to_bits();
        let hash = Self::key_hash(&item.text, size_bits, config.family.as_deref());
        self.buckets.get(&hash)?.iter().find_map(|entry| {
            (entry.text == item.text
                && entry.size_bits == size_bits
                && entry.family == config.family)
                .then_some(&entry.buffer)
        })
    }

    /// Shapes `item` into the cache unless an identical
    /// (text, size, family) buffer is already there.
    fn ensure(
        &mut self,
        font_system: &mut glyphon::FontSystem,
        item: &TextItem,
        config: &FontConfig,
    ) {
        if self.get(item, config).is_some() {
            self.hits += 1;
            return;
        }
        self.misses += 1;
        let buffer = shape_buffer(font_system, &item.text, item.font_size_px, config);
        let size_bits = item.font_size_px.to_bits();
        let hash = Self::key_hash(&item.text, size_bits, config.family.as_deref());
        self.buckets.entry(hash).or_default().push(CachedText {
            text: item.text.clone(),
            size_bits,
            family: config.family.clone(),
            buffer,
        });
        self.len += 1;
    }

    /// Clears the cache when it grew past its capacity. Called at
    /// frame start only, never while a frame is using entries.
    fn evict_if_over_capacity(&mut self) {
        if self.len > self.capacity {
            self.buckets.clear();
            self.len = 0;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use foxgui::Color as CoreColor;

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
        assert!(scissor_rect([10.0, 10.0, 10.0, 50.0], 200, 100).is_none());
        assert!(scissor_rect([300.0, 0.0, 400.0, 50.0], 200, 100).is_none());
        assert!(scissor_rect([0.0, 0.0, 10.0, 10.0], 200, 100).is_some());
    }

    #[test]
    fn vertex_serialization_layout_and_no_growth_after_warmup() {
        // 324 vertices: one bordered rounded rect (see tessellate
        // tests). Serializing into a warmed-up reusable buffer must
        // not grow or move it — the structural proof that there is
        // no per-vertex allocation left; the loop body only extends
        // the reserved buffer with stack byte arrays.
        let vertices: Vec<Vertex> = (0..324)
            .map(|i| Vertex {
                pos: [i as f32, i as f32 + 0.5],
                color: [1.0, 0.5, 0.25, 1.0],
            })
            .collect();
        let mut bytes = Vec::new();
        write_vertex_bytes(&vertices, &mut bytes);
        assert_eq!(bytes.len(), 324 * 24);
        // Layout: pos at offset 0, color at offset 8, stride 24.
        assert_eq!(&bytes[0..4], &0.0f32.to_ne_bytes());
        assert_eq!(&bytes[4..8], &0.5f32.to_ne_bytes());
        assert_eq!(&bytes[8..12], &1.0f32.to_ne_bytes());
        assert_eq!(&bytes[24..28], &1.0f32.to_ne_bytes());

        let (ptr, capacity) = (bytes.as_ptr(), bytes.capacity());
        bytes.clear();
        write_vertex_bytes(&vertices, &mut bytes);
        assert_eq!(bytes.len(), 324 * 24);
        assert_eq!(bytes.as_ptr(), ptr, "buffer must be reused in place");
        assert_eq!(bytes.capacity(), capacity, "buffer must not grow");
    }

    #[test]
    fn vertex_buffer_capacity_only_grows() {
        // Fits: no new GPU buffer.
        assert_eq!(grown_capacity(4096, 4096), None);
        assert_eq!(grown_capacity(4096, 24), None);
        // First use and growth: doubled, at least the minimum.
        assert_eq!(grown_capacity(0, 24), Some(MIN_VERTEX_CAPACITY));
        assert_eq!(grown_capacity(4096, 4097), Some(8192));
        assert_eq!(grown_capacity(4096, 100_000), Some(131_072));
    }

    fn text_item(text: &str, font_size_px: f32) -> TextItem {
        TextItem {
            pos: [0.0, 0.0],
            text: text.to_string(),
            color: CoreColor::WHITE,
            font_size_px,
            clip: [0.0, 0.0, 200.0, 100.0],
        }
    }

    #[test]
    fn shaped_text_cache_reuses_unchanged_text() {
        let fonts = SharedFontSystem::new();
        let mut font_system = fonts.lock();
        let config = FontConfig::default();
        let mut cache = ShapedTextCache::new(4);

        let label = text_item("Volume", 16.0);
        cache.ensure(&mut font_system, &label, &config);
        let first = cache.get(&label, &config).expect("shaped above");
        let first_ptr = std::ptr::from_ref(first);

        // Same text + size + family: hit, same buffer, no re-shaping.
        cache.ensure(&mut font_system, &label, &config);
        assert_eq!((cache.hits, cache.misses), (1, 1));
        let again = cache.get(&label, &config).expect("still cached");
        assert_eq!(std::ptr::from_ref(again), first_ptr);

        // Different size or text: separate entries.
        cache.ensure(&mut font_system, &text_item("Volume", 20.0), &config);
        cache.ensure(&mut font_system, &text_item("Mute", 16.0), &config);
        assert_eq!((cache.hits, cache.misses), (1, 3));
        assert_eq!(cache.len, 3);

        // A different family is a different entry even for the same
        // text and size.
        let other_family = FontConfig::with_family("DejaVu Sans");
        assert!(cache.get(&label, &other_family).is_none());
        cache.ensure(&mut font_system, &label, &other_family);
        assert_eq!(cache.len, 4);
    }

    #[test]
    fn shaped_text_cache_is_bounded() {
        let fonts = SharedFontSystem::new();
        let mut font_system = fonts.lock();
        let config = FontConfig::default();
        let mut cache = ShapedTextCache::new(2);
        for text in ["a", "b", "c"] {
            cache.ensure(&mut font_system, &text_item(text, 16.0), &config);
        }
        assert_eq!(cache.len, 3);
        // Eviction happens at frame start, all at once.
        cache.evict_if_over_capacity();
        assert_eq!(cache.len, 0);
        assert!(cache.get(&text_item("a", 16.0), &config).is_none());
        // Under capacity: nothing is evicted.
        cache.ensure(&mut font_system, &text_item("a", 16.0), &config);
        cache.evict_if_over_capacity();
        assert_eq!(cache.len, 1);
    }
}

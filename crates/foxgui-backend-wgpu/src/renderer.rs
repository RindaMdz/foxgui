//! Renderer wgpu untuk `DrawData` core.
//!
//! Mengikuti kontrak `docs/backend-contract.md`:
//! - geometri logis dikalikan `pixels_per_point` tepat satu kali
//!   (di [`crate::tessellate`]);
//! - painter's order dipertahankan persis, termasuk melintasi clip
//!   dan pergantian bentuk/teks — tiap segmen digambar dalam render
//!   pass-nya sendiri yang di-submit berurutan;
//! - clip efektif menjadi scissor rect apa adanya (di-clamp ke
//!   framebuffer);
//! - warna: target `*Srgb` menerima nilai linear dan blending
//!   terjadi di ruang linear (format meng-encode kembali ke sRGB
//!   saat menulis), target non-sRGB menerima nilai sRGB apa adanya.
//!   Tidak ada konversi gamma ganda di kedua jalur.
//!
//! Teks digambar glyphon (cosmic-text, font sistem) ke atlas yang
//! formatnya sama dengan target, sehingga glyphon menerapkan
//! konversi sRGB yang sama seperti jalur bentuk.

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
    // Piksel fisik (asal kiri-atas) -> clip space.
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

/// Renderer FoxGui di atas wgpu.
///
/// Dibuat sekali untuk satu format target (biasanya format surface);
/// panggil [`WgpuRenderer::render`] tiap frame dengan `DrawData`
/// hasil `FoxGui::end_frame`.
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
    /// Membuat renderer untuk target berformat `format`.
    ///
    /// Pilih format sRGB dari surface bila tersedia (mis.
    /// `Bgra8UnormSrgb`) agar blending terjadi di ruang linear;
    /// format non-sRGB juga didukung dengan blending ruang sRGB.
    pub fn new(device: &wgpu::Device, queue: &wgpu::Queue, format: wgpu::TextureFormat) -> Self {
        Self::with_text(
            device,
            queue,
            format,
            SharedFontSystem::new(),
            FontConfig::default(),
        )
    }

    /// Membuat renderer dengan sistem font bersama dan pilihan
    /// font tertentu.
    ///
    /// Berikan [`SharedFontSystem`] yang sama kepada
    /// [`CosmicTextMeasurer`] yang dipasang ke core (atau ambil
    /// measurer-nya dari [`WgpuRenderer::text_measurer`]) agar
    /// pengukuran layout dan penggambaran glyph memakai font dan
    /// shaping yang sama persis.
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
                    // Blending src-alpha standar, alpha lurus
                    // (kontrak butir 3).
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

    /// Format target renderer ini.
    pub fn format(&self) -> wgpu::TextureFormat {
        self.format
    }

    /// Measurer teks yang berbagi sistem font dan pilihan font
    /// renderer ini. Pasang ke core dengan
    /// `gui.set_text_measurer(renderer.text_measurer())` sebelum
    /// frame pertama agar layout memakai metrik yang sama dengan
    /// yang digambar. Runner [`crate::app`] melakukannya otomatis.
    pub fn text_measurer(&self) -> CosmicTextMeasurer {
        self.fonts.measurer(self.font_config.clone())
    }

    /// Apakah ada font sistem yang dapat dipakai renderer dan
    /// measurer-nya. `false` berarti pengukuran jatuh ke
    /// aproksimasi core dan teks mungkin tidak tergambar.
    pub fn has_system_fonts(&self) -> bool {
        self.fonts.has_fonts()
    }

    /// Menggambar satu frame `draw_data` ke `view` berukuran fisik
    /// `target_size`, membersihkan target dengan `clear_color`
    /// terlebih dahulu.
    ///
    /// Segmen bentuk/teks di-submit berurutan dalam render pass
    /// terpisah agar painter's order dan clip persis seperti daftar
    /// core; pass pertama membersihkan, berikutnya memuat isi lama.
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
            // Tetap bersihkan target walau tidak ada yang digambar.
            self.submit_pass(device, queue, view, Some(clear), None, |_| {});
            return;
        }

        for (index, segment) in segments.iter().enumerate() {
            let load_clear = if index == 0 { Some(clear) } else { None };
            if clip_is_empty(segment.clip(), width, height) {
                // Tidak ada yang terlihat; pass hanya untuk clear awal.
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
        // Buffer cosmic-text per item lewat helper shaping yang
        // sama dengan measurer (crate::text::shape_buffer): metrik
        // em = font_size fisik, tinggi baris = font_size fisik *
        // LINE_HEIGHT_SCALE, lebar tak dibatasi (core tidak
        // melakukan wrapping). Satu lock FontSystem untuk shaping
        // + prepare segmen ini.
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
            // Atlas penuh dsb.: lewati segmen teks ini daripada
            // panic — kontrak mewajibkan backend tidak panic karena
            // teks. Segmen berikutnya tetap digambar; clear awal
            // tetap dilakukan bila ini segmen pertama.
            if load_clear.is_some() {
                self.submit_pass(device, queue, view, load_clear, None, |_| {});
            }
            return;
        }
        // glyphon menerapkan scissor lewat bounds tiap TextArea;
        // scissor pass tetap dipasang agar konsisten dengan bentuk.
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

/// Clip fisik `[kiri, atas, kanan, bawah]` → scissor wgpu yang
/// di-clamp ke framebuffer (kontrak butir 5). `None` berarti clip
/// kosong di framebuffer; pemanggil melewati gambar segmen itu.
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

/// Apakah clip fisik tidak menyisakan area terlihat di framebuffer.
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

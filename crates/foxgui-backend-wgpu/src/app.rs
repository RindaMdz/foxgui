//! Runner aplikasi: window winit + surface wgpu + frame loop FoxGui.
//!
//! Ini jalur termudah memakai backend: beri judul, ukuran, dan
//! closure UI; runner mengurus event loop, inisialisasi GPU,
//! penerjemahan event menjadi `Input`, dan menggambar `DrawData`
//! tiap frame.
//!
//! Runner ini aplikasi satu window: semua event diteruskan ke GUI.
//! `wants_mouse_input()`/`wants_keyboard_input()` core relevan bila
//! GUI ditanam di aplikasi yang lebih besar (mis. viewport game);
//! di sini tidak ada aplikasi di belakang GUI yang perlu dilindungi.
//!
//! Sebelum frame pertama, runner memasang
//! [`CosmicTextMeasurer`](crate::text::CosmicTextMeasurer) yang
//! berbagi sistem font dengan renderer ke `FoxGui`, jadi layout
//! widget memakai metrik font asli yang sama dengan yang digambar
//! (fallback ke aproksimasi core bila tidak ada font sistem).
//!
//! Loop-nya **redraw berkelanjutan** yang dibatasi vsync
//! (`PresentMode::Fifo`): sederhana dan benar untuk GUI interaktif
//! (kursor teks berkedip, drag, hover selalu mutakhir tanpa perlu
//! melacak invalidasi). Harganya CPU/GPU bekerja tiap refresh
//! display walau UI diam; optimasi on-demand adalah pekerjaan
//! berikutnya, bukan prototipe ini.

use crate::platform::InputAccumulator;
use crate::renderer::WgpuRenderer;
use crate::text::{FontConfig, SharedFontSystem};
use foxgui::{Color, FoxGui, MouseCursor};
use std::sync::Arc;
use std::time::Instant;
use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::WindowEvent;
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::window::{CursorIcon, Window, WindowId};

/// Konfigurasi window aplikasi FoxGui.
#[derive(Debug, Clone)]
pub struct AppConfig {
    /// Judul window.
    pub title: String,
    /// Ukuran awal area gambar dalam piksel logis.
    pub size: (f64, f64),
    /// Warna latar di belakang UI (sRGB, alpha lurus).
    pub clear_color: Color,
    /// Nama keluarga font yang diutamakan untuk teks, mis.
    /// `Some("DejaVu Sans".to_string())`. `None` (bawaan) memakai
    /// keluarga generik sans-serif sistem. Keluarga yang tidak
    /// terpasang jatuh ke fallback font cosmic-text, bukan error.
    /// Pengukuran layout dan penggambaran memakai pilihan yang
    /// sama, jadi keduanya selalu sepakat.
    pub font_family: Option<String>,
    /// Berhenti otomatis setelah sekian frame tergambar.
    /// `None` = jalan sampai window ditutup. Berguna untuk smoke
    /// test headless.
    pub max_frames: Option<u64>,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            title: "FoxGui".to_string(),
            size: (900.0, 640.0),
            clear_color: Color::rgb(24, 26, 32),
            font_family: None,
            max_frames: None,
        }
    }
}

/// Menjalankan aplikasi FoxGui sampai window ditutup.
///
/// Closure `ui` dipanggil sekali per frame di antara
/// `begin_frame`/`end_frame` yang diurus runner; di dalamnya panggil
/// widget seperti biasa. State aplikasi ditangkap closure secara
/// mutabel.
///
/// # Panics
/// Panic bila event loop, window, adapter, atau device GPU tidak
/// dapat dibuat (mis. tidak ada display/GPU sama sekali).
pub fn run(config: AppConfig, ui: impl FnMut(&mut FoxGui) + 'static) {
    let event_loop = EventLoop::new().expect("membuat event loop winit");
    event_loop.set_control_flow(ControlFlow::Poll);
    let mut app = App {
        config,
        ui: Box::new(ui),
        state: None,
    };
    event_loop.run_app(&mut app).expect("event loop winit");
}

struct App {
    config: AppConfig,
    ui: Box<dyn FnMut(&mut FoxGui)>,
    state: Option<WindowState>,
}

struct WindowState {
    instance: wgpu::Instance,
    device: wgpu::Device,
    queue: wgpu::Queue,
    surface: wgpu::Surface<'static>,
    surface_config: wgpu::SurfaceConfiguration,
    renderer: WgpuRenderer,
    gui: FoxGui,
    input: InputAccumulator,
    last_frame: Instant,
    frames_drawn: u64,
    // Window disimpan terakhir agar drop setelah surface
    // (menghindari crash wgpu saat window ditutup).
    window: Arc<Window>,
}

impl ApplicationHandler for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.state.is_some() {
            return;
        }
        let attributes = Window::default_attributes()
            .with_inner_size(LogicalSize::new(self.config.size.0, self.config.size.1))
            .with_title(self.config.title.clone());
        let window = Arc::new(
            event_loop
                .create_window(attributes)
                .expect("membuat window winit"),
        );
        let font_config = FontConfig {
            family: self.config.font_family.clone(),
        };
        self.state = Some(pollster::block_on(WindowState::new(
            window,
            event_loop,
            font_config,
        )));
    }

    fn window_event(
        &mut self,
        event_loop: &ActiveEventLoop,
        _window_id: WindowId,
        event: WindowEvent,
    ) {
        let Some(state) = &mut self.state else {
            return;
        };
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::RedrawRequested => {
                state.draw_frame(&mut self.ui, &self.config);
                if let Some(max) = self.config.max_frames {
                    if state.frames_drawn >= max {
                        event_loop.exit();
                    }
                }
            }
            WindowEvent::Resized(size) => {
                state.resize(size.width, size.height);
                state.input.handle_event(&event);
            }
            WindowEvent::ScaleFactorChanged { .. } => {
                state.input.handle_event(&event);
                let size = state.window.inner_size();
                state.resize(size.width, size.height);
            }
            _ => {
                state.input.handle_event(&event);
            }
        }
    }

    fn about_to_wait(&mut self, _event_loop: &ActiveEventLoop) {
        if let Some(state) = &self.state {
            state.window.request_redraw();
        }
    }
}

impl WindowState {
    async fn new(
        window: Arc<Window>,
        event_loop: &ActiveEventLoop,
        font_config: FontConfig,
    ) -> Self {
        let physical = window.inner_size();
        let scale = window.scale_factor() as f32;

        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_with_display_handle(
            Box::new(event_loop.owned_display_handle()),
        ));
        let surface = instance
            .create_surface(window.clone())
            .expect("membuat surface wgpu");
        let adapter = instance
            .request_adapter(&wgpu::RequestAdapterOptions {
                power_preference: wgpu::PowerPreference::default(),
                compatible_surface: Some(&surface),
                force_fallback_adapter: false,
                apply_limit_buckets: false,
            })
            .await
            .expect("adapter GPU tidak ditemukan");
        let (device, queue) = adapter
            .request_device(&wgpu::DeviceDescriptor::default())
            .await
            .expect("membuat device wgpu");

        let caps = surface.get_capabilities(&adapter);
        // Utamakan format sRGB agar blending linear (kontrak butir 3);
        // renderer menyesuaikan diri bila hanya ada format non-sRGB.
        let format = caps
            .formats
            .iter()
            .copied()
            .find(|f| f.is_srgb())
            .unwrap_or(caps.formats[0]);
        let alpha_mode = if caps.alpha_modes.contains(&wgpu::CompositeAlphaMode::Opaque) {
            wgpu::CompositeAlphaMode::Opaque
        } else {
            caps.alpha_modes[0]
        };
        let surface_config = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format,
            width: physical.width.max(1),
            height: physical.height.max(1),
            present_mode: wgpu::PresentMode::Fifo,
            alpha_mode,
            view_formats: vec![],
            desired_maximum_frame_latency: 2,
            color_space: wgpu::SurfaceColorSpace::Auto,
        };
        surface.configure(&device, &surface_config);

        // Satu FontSystem bersama untuk renderer dan measurer:
        // layout core mengukur dengan font/shaping yang sama dengan
        // yang menggambar glyph (Tahap 3). Bila tidak ada font
        // sistem, measurer jatuh ke aproksimasi core (tidak panic).
        let renderer = WgpuRenderer::with_text(
            &device,
            &queue,
            format,
            SharedFontSystem::new(),
            font_config,
        );
        let mut gui = FoxGui::new();
        gui.set_text_measurer(renderer.text_measurer());
        let mut input = InputAccumulator::new();
        input.set_window_geometry(physical.width, physical.height, scale);

        Self {
            instance,
            device,
            queue,
            surface,
            surface_config,
            renderer,
            gui,
            input,
            last_frame: Instant::now(),
            frames_drawn: 0,
            window,
        }
    }

    fn resize(&mut self, width: u32, height: u32) {
        if width == 0 || height == 0 {
            return;
        }
        self.surface_config.width = width;
        self.surface_config.height = height;
        self.surface.configure(&self.device, &self.surface_config);
        let scale = self.window.scale_factor() as f32;
        self.input.set_window_geometry(width, height, scale);
    }

    fn draw_frame(&mut self, ui: &mut dyn FnMut(&mut FoxGui), config: &AppConfig) {
        let now = Instant::now();
        let delta = now.duration_since(self.last_frame).as_secs_f32();
        self.last_frame = now;

        // Geometri dari window adalah sumber kebenaran; sinkronkan
        // tiap frame agar perubahan skala/resize tidak pernah basi.
        let physical = self.window.inner_size();
        let scale = self.window.scale_factor() as f32;
        self.input
            .set_window_geometry(physical.width, physical.height, scale);
        if physical.width != self.surface_config.width
            || physical.height != self.surface_config.height
        {
            self.resize(physical.width, physical.height);
        }

        let input = self.input.take_input(delta);
        self.gui.begin_frame(input);
        ui(&mut self.gui);
        let draw_data = self.gui.end_frame();
        // Core meminta bentuk kursor (resize tepi window, I-beam
        // teks); backend menerapkannya ke kursor sistem.
        self.window.set_cursor(match draw_data.mouse_cursor {
            MouseCursor::Text => CursorIcon::Text,
            MouseCursor::ResizeHorizontal => CursorIcon::EwResize,
            MouseCursor::ResizeVertical => CursorIcon::NsResize,
            MouseCursor::ResizeDiagonal => CursorIcon::NwseResize,
            _ => CursorIcon::Default,
        });

        let frame = match self.surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(frame)
            | wgpu::CurrentSurfaceTexture::Suboptimal(frame) => frame,
            wgpu::CurrentSurfaceTexture::Outdated => {
                self.surface.configure(&self.device, &self.surface_config);
                return;
            }
            wgpu::CurrentSurfaceTexture::Lost => {
                if let Ok(surface) = self.instance.create_surface(self.window.clone()) {
                    self.surface = surface;
                    self.surface.configure(&self.device, &self.surface_config);
                }
                return;
            }
            wgpu::CurrentSurfaceTexture::Timeout | wgpu::CurrentSurfaceTexture::Occluded => return,
            wgpu::CurrentSurfaceTexture::Validation => return,
        };
        let view = frame
            .texture
            .create_view(&wgpu::TextureViewDescriptor::default());
        self.renderer.render(
            &self.device,
            &self.queue,
            &view,
            (self.surface_config.width, self.surface_config.height),
            &draw_data,
            config.clear_color,
        );
        self.queue.present(frame);
        self.frames_drawn += 1;
    }
}

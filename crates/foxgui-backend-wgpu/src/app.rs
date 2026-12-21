//! Application runner: winit window + wgpu surface + FoxGui frame loop.
//!
//! This is the easiest way to use the backend: provide a title, a size, and
//! a UI closure; the runner handles the event loop, GPU initialization,
//! translating events into `Input`, and drawing `DrawData`
//! every frame.
//!
//! This runner is a single-window application: all events go to the GUI.
//! The core's `wants_mouse_input()`/`wants_keyboard_input()` matter when
//! the GUI is embedded in a larger application (e.g. a game viewport);
//! here there is no application behind the GUI to protect.
//!
//! Before the first frame, the runner installs a
//! [`CosmicTextMeasurer`](crate::text::CosmicTextMeasurer) that
//! shares the renderer's font system into `FoxGui`, so widget layout
//! uses the same real font metrics as what gets drawn
//! (falling back to the core approximation when there are no system fonts).
//!
//! The loop is a **continuous redraw** bounded by vsync
//! (`PresentMode::Fifo`) while the window is visible: simple and correct
//! for an interactive GUI (blinking text cursor, drag, and hover always
//! stay up to date without tracking invalidation). The cost is CPU/GPU
//! work on every display refresh even when the UI is idle; on-demand
//! invalidation is future work.
//!
//! ## Frames that cannot be presented
//!
//! The surface texture is acquired **before** the UI frame runs. If
//! acquisition fails (timeout, occluded/minimized window, outdated or
//! lost surface), the frame is skipped entirely: the UI closure is not
//! called, application state is not mutated, and accumulated input
//! (clicks, key presses, typed text, scroll) is **held** and delivered
//! to the next frame that can be presented, instead of being silently
//! dropped. Outdated/lost surfaces are reconfigured/recreated and
//! acquisition is retried once within the same frame before skipping.
//!
//! While frames keep being skipped, redraws back off exponentially
//! (16 ms doubling up to 250 ms) and the event loop waits instead of
//! polling, so an occluded or minimized window does not burn CPU.
//! A surface validation error or a lost GPU device is not retried
//! forever: the loop stops and [`try_run`] returns the error.

use crate::platform::InputAccumulator;
use crate::renderer::WgpuRenderer;
use crate::text::{FontConfig, SharedFontSystem};
use foxgui::{Color, FoxGui, MouseCursor};
use std::fmt;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::WindowEvent;
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::window::{CursorIcon, Window, WindowId};

/// Configuration for a FoxGui application window.
///
/// `#[non_exhaustive]`: new options may be added without a
/// breaking change, so this struct cannot be built with a struct
/// literal outside this crate. Start from [`AppConfig::default`]
/// and either set its public fields or chain the `with_*`
/// builder methods:
///
/// ```no_run
/// use foxgui_backend_wgpu::AppConfig;
///
/// let config = AppConfig::default()
///     .with_title("My App")
///     .with_size(1024.0, 768.0);
/// ```
#[derive(Debug, Clone)]
#[non_exhaustive]
pub struct AppConfig {
    /// Window title.
    pub title: String,
    /// Initial size of the drawing area in logical pixels.
    pub size: (f64, f64),
    /// Background color behind the UI (sRGB, straight alpha).
    pub clear_color: Color,
    /// Preferred font family name for text, e.g.
    /// `Some("DejaVu Sans".to_string())`. `None` (the default) uses the
    /// system's generic sans-serif family. A family that is not
    /// installed falls back to cosmic-text font fallback, not an error.
    /// Layout measurement and drawing use the same choice,
    /// so the two always agree.
    pub font_family: Option<String>,
    /// Stop automatically after this many frames have been drawn.
    /// `None` = run until the window is closed. Useful for headless
    /// smoke tests. Only frames that were actually presented count;
    /// skipped frames (occluded, surface not ready) do not.
    pub max_frames: Option<u64>,
}

impl AppConfig {
    /// Sets the window title.
    pub fn with_title(mut self, title: impl Into<String>) -> Self {
        self.title = title.into();
        self
    }

    /// Sets the initial size of the drawing area in logical pixels.
    pub fn with_size(mut self, width: f64, height: f64) -> Self {
        self.size = (width, height);
        self
    }

    /// Sets the background color behind the UI
    /// (sRGB, straight alpha).
    pub fn with_clear_color(mut self, clear_color: Color) -> Self {
        self.clear_color = clear_color;
        self
    }

    /// Sets the preferred font family name for text; see
    /// [`AppConfig::font_family`] for the fallback semantics.
    pub fn with_font_family(mut self, font_family: impl Into<String>) -> Self {
        self.font_family = Some(font_family.into());
        self
    }

    /// Stops automatically after this many presented frames;
    /// see [`AppConfig::max_frames`].
    pub fn with_max_frames(mut self, max_frames: u64) -> Self {
        self.max_frames = Some(max_frames);
        self
    }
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

/// Why a FoxGui application could not start, or had to stop.
///
/// Returned by [`try_run`]. The enum is `#[non_exhaustive]`: match
/// with a wildcard arm so new failure modes can be added without
/// breaking downstream code.
#[derive(Debug)]
#[non_exhaustive]
pub enum BackendError {
    /// The winit event loop could not be created or run
    /// (for example, there is no display server).
    EventLoop(winit::error::EventLoopError),
    /// The OS window could not be created.
    Window(winit::error::OsError),
    /// The wgpu surface for the window could not be created.
    Surface(wgpu::CreateSurfaceError),
    /// No GPU adapter compatible with the surface was found.
    Adapter(wgpu::RequestAdapterError),
    /// The GPU device could not be created from the adapter.
    Device(wgpu::RequestDeviceError),
    /// The surface offers no usable texture format or alpha mode.
    UnsupportedSurface(String),
    /// The GPU device was lost while running (driver reset, GPU
    /// removal, ...). The runner stops instead of spinning on a
    /// dead device.
    DeviceLost {
        /// Why wgpu reports the device was lost.
        reason: wgpu::DeviceLostReason,
        /// Human-readable detail from wgpu.
        message: String,
    },
    /// A wgpu validation error was reported while acquiring or
    /// presenting a frame. This indicates a bug or a broken driver;
    /// the runner stops and reports it instead of silently
    /// discarding every following frame.
    Validation(String),
}

impl fmt::Display for BackendError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            BackendError::EventLoop(e) => write!(f, "event loop failed: {e}"),
            BackendError::Window(e) => write!(f, "window creation failed: {e}"),
            BackendError::Surface(e) => write!(f, "surface creation failed: {e}"),
            BackendError::Adapter(e) => write!(f, "no compatible GPU adapter: {e}"),
            BackendError::Device(e) => write!(f, "GPU device creation failed: {e}"),
            BackendError::UnsupportedSurface(message) => {
                write!(f, "unsupported surface: {message}")
            }
            BackendError::DeviceLost { reason, message } => {
                write!(f, "GPU device lost ({reason:?}): {message}")
            }
            BackendError::Validation(message) => {
                write!(f, "GPU validation error: {message}")
            }
        }
    }
}

impl std::error::Error for BackendError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            BackendError::EventLoop(e) => Some(e),
            BackendError::Window(e) => Some(e),
            BackendError::Surface(e) => Some(e),
            BackendError::Adapter(e) => Some(e),
            BackendError::Device(e) => Some(e),
            BackendError::UnsupportedSurface(_)
            | BackendError::DeviceLost { .. }
            | BackendError::Validation(_) => None,
        }
    }
}

/// Runs a FoxGui application until the window is closed.
///
/// The `ui` closure is called once per presented frame between the
/// `begin_frame`/`end_frame` calls handled by the runner; call
/// widgets as usual inside it. Application state is captured mutably
/// by the closure.
///
/// # Panics
/// Panics if the application cannot start or has to stop with an
/// error (see [`try_run`] to handle that error instead).
pub fn run(config: AppConfig, ui: impl FnMut(&mut FoxGui) + 'static) {
    if let Err(error) = try_run(config, ui) {
        panic!("FoxGui application failed: {error}");
    }
}

/// Runs a FoxGui application until the window is closed, reporting
/// startup and fatal runtime failures as a [`BackendError`]
/// instead of panicking.
///
/// The `ui` closure is called once per presented frame; frames that
/// cannot be presented (occluded/minimized window, surface not
/// ready) do not call it and do not consume accumulated input —
/// see the module documentation.
pub fn try_run(
    config: AppConfig,
    ui: impl FnMut(&mut FoxGui) + 'static,
) -> Result<(), BackendError> {
    let event_loop = EventLoop::new().map_err(BackendError::EventLoop)?;
    event_loop.set_control_flow(ControlFlow::Poll);
    let mut app = App {
        config,
        ui: Box::new(ui),
        state: None,
        result: Ok(()),
        occluded: false,
        backoff: FrameBackoff::default(),
        retry_at: None,
    };
    event_loop
        .run_app(&mut app)
        .map_err(BackendError::EventLoop)?;
    app.result
}

struct App {
    config: AppConfig,
    ui: Box<dyn FnMut(&mut FoxGui)>,
    state: Option<WindowState>,
    /// First fatal error, returned by `try_run` after the loop exits.
    result: Result<(), BackendError>,
    occluded: bool,
    backoff: FrameBackoff,
    /// Earliest instant the next redraw attempt is allowed while
    /// frames are being skipped.
    retry_at: Option<Instant>,
}

impl App {
    fn fail(&mut self, event_loop: &ActiveEventLoop, error: BackendError) {
        if self.result.is_ok() {
            self.result = Err(error);
        }
        event_loop.exit();
    }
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
    /// Fatal GPU error reported asynchronously (device lost or an
    /// uncaptured validation error); checked before each frame.
    fatal: Arc<Mutex<Option<BackendError>>>,
    // Window is kept last so it drops after the surface
    // (avoiding a wgpu crash when the window closes).
    window: Arc<Window>,
}

/// What acquiring a surface texture concluded, reduced to a plain
/// value so the frame-loop policy can be unit-tested without a GPU.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SurfaceStatus {
    Success,
    Suboptimal,
    Timeout,
    Occluded,
    Outdated,
    Lost,
    Validation,
}

/// What the frame loop should do for a [`SurfaceStatus`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SurfaceAction {
    /// Run the UI and present. `reconfigure_after` is set for a
    /// suboptimal texture: present this frame, then reconfigure so
    /// the next one matches the surface again.
    Present { reconfigure_after: bool },
    /// Reconfigure the existing surface, then retry acquisition
    /// once before giving up on this frame.
    ReconfigureAndRetry,
    /// Recreate the surface, reconfigure, then retry acquisition
    /// once before giving up on this frame.
    RecreateAndRetry,
    /// Skip the frame without consuming input and wait (with
    /// backoff) before trying again.
    Wait,
    /// Stop the application with an error; retrying would spin.
    Fail,
}

fn surface_action(status: SurfaceStatus) -> SurfaceAction {
    match status {
        SurfaceStatus::Success => SurfaceAction::Present {
            reconfigure_after: false,
        },
        SurfaceStatus::Suboptimal => SurfaceAction::Present {
            reconfigure_after: true,
        },
        SurfaceStatus::Outdated => SurfaceAction::ReconfigureAndRetry,
        SurfaceStatus::Lost => SurfaceAction::RecreateAndRetry,
        SurfaceStatus::Timeout | SurfaceStatus::Occluded => SurfaceAction::Wait,
        SurfaceStatus::Validation => SurfaceAction::Fail,
    }
}

/// Exponential backoff for skipped frames: 16 ms doubling up to a
/// 250 ms cap, reset by the first presented frame. Pure value so
/// the throttle policy is unit-testable.
#[derive(Debug, Default)]
struct FrameBackoff {
    skipped: u32,
}

impl FrameBackoff {
    const BASE: Duration = Duration::from_millis(16);
    const MAX: Duration = Duration::from_millis(250);

    /// Records a skipped frame and returns how long to wait
    /// before the next redraw attempt.
    fn skip(&mut self) -> Duration {
        let shift = self.skipped.min(4);
        self.skipped = self.skipped.saturating_add(1);
        (Self::BASE * (1 << shift)).min(Self::MAX)
    }

    fn reset(&mut self) {
        self.skipped = 0;
    }
}

/// Outcome of one redraw attempt.
enum FrameOutcome {
    Presented,
    /// Frame skipped; input is still held in the accumulator.
    Skipped,
    Fatal(BackendError),
}

impl ApplicationHandler for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.state.is_some() || self.result.is_err() {
            return;
        }
        let attributes = Window::default_attributes()
            .with_inner_size(LogicalSize::new(self.config.size.0, self.config.size.1))
            .with_title(self.config.title.clone());
        let window = match event_loop.create_window(attributes) {
            Ok(window) => Arc::new(window),
            Err(error) => {
                self.fail(event_loop, BackendError::Window(error));
                return;
            }
        };
        let font_config = FontConfig {
            family: self.config.font_family.clone(),
        };
        match pollster::block_on(WindowState::new(window, event_loop, font_config)) {
            Ok(state) => self.state = Some(state),
            Err(error) => self.fail(event_loop, error),
        }
    }

    fn window_event(
        &mut self,
        event_loop: &ActiveEventLoop,
        _window_id: WindowId,
        event: WindowEvent,
    ) {
        if matches!(event, WindowEvent::CloseRequested) {
            event_loop.exit();
            return;
        }
        if let WindowEvent::Occluded(occluded) = event {
            self.occluded = occluded;
            if !occluded {
                // Visible again: retry immediately, no backoff.
                self.backoff.reset();
                self.retry_at = None;
                if let Some(state) = &self.state {
                    state.window.request_redraw();
                }
            }
            return;
        }
        let Some(state) = &mut self.state else {
            return;
        };
        match event {
            WindowEvent::RedrawRequested => {
                if self.occluded {
                    return;
                }
                match state.draw_frame(&mut self.ui, &self.config) {
                    FrameOutcome::Presented => {
                        self.backoff.reset();
                        self.retry_at = None;
                        if let Some(max) = self.config.max_frames {
                            if state.frames_drawn >= max {
                                event_loop.exit();
                            }
                        }
                    }
                    FrameOutcome::Skipped => {
                        let delay = self.backoff.skip();
                        self.retry_at = Some(Instant::now() + delay);
                    }
                    FrameOutcome::Fatal(error) => self.fail(event_loop, error),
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

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        let Some(state) = &self.state else {
            return;
        };
        if self.occluded {
            // Nothing to draw and nothing to poll: sleep until the
            // OS tells us the window is visible again.
            event_loop.set_control_flow(ControlFlow::Wait);
            return;
        }
        if let Some(retry_at) = self.retry_at {
            if Instant::now() < retry_at {
                event_loop.set_control_flow(ControlFlow::WaitUntil(retry_at));
                return;
            }
            self.retry_at = None;
        }
        event_loop.set_control_flow(ControlFlow::Poll);
        state.window.request_redraw();
    }
}

impl WindowState {
    async fn new(
        window: Arc<Window>,
        event_loop: &ActiveEventLoop,
        font_config: FontConfig,
    ) -> Result<Self, BackendError> {
        let physical = window.inner_size();
        let scale = window.scale_factor() as f32;

        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_with_display_handle(
            Box::new(event_loop.owned_display_handle()),
        ));
        let surface = instance
            .create_surface(window.clone())
            .map_err(BackendError::Surface)?;
        let adapter = instance
            .request_adapter(&wgpu::RequestAdapterOptions {
                power_preference: wgpu::PowerPreference::default(),
                compatible_surface: Some(&surface),
                force_fallback_adapter: false,
                apply_limit_buckets: false,
            })
            .await
            .map_err(BackendError::Adapter)?;
        let (device, queue) = adapter
            .request_device(&wgpu::DeviceDescriptor::default())
            .await
            .map_err(BackendError::Device)?;

        // Fatal GPU failures arrive asynchronously. Record the
        // first one; the frame loop checks before drawing and
        // stops with that error instead of spinning on a dead
        // device or discarding frames after a validation error.
        let fatal: Arc<Mutex<Option<BackendError>>> = Arc::new(Mutex::new(None));
        let fatal_lost = Arc::clone(&fatal);
        device.set_device_lost_callback(move |reason, message| {
            // `Destroyed` is an intentional teardown, not a failure.
            if reason == wgpu::DeviceLostReason::Destroyed {
                return;
            }
            if let Ok(mut slot) = fatal_lost.lock() {
                if slot.is_none() {
                    *slot = Some(BackendError::DeviceLost { reason, message });
                }
            }
        });
        let fatal_error = Arc::clone(&fatal);
        device.on_uncaptured_error(Arc::new(move |error: wgpu::Error| {
            if let Ok(mut slot) = fatal_error.lock() {
                if slot.is_none() {
                    *slot = Some(BackendError::Validation(error.to_string()));
                }
            }
        }));

        let caps = surface.get_capabilities(&adapter);
        // Prefer an sRGB format so blending is linear (contract item 3);
        // the renderer adapts if only non-sRGB formats are available.
        let format = caps
            .formats
            .iter()
            .copied()
            .find(|f| f.is_srgb())
            .or_else(|| caps.formats.first().copied())
            .ok_or_else(|| {
                BackendError::UnsupportedSurface("surface reports no texture formats".to_string())
            })?;
        let alpha_mode = if caps.alpha_modes.contains(&wgpu::CompositeAlphaMode::Opaque) {
            wgpu::CompositeAlphaMode::Opaque
        } else {
            caps.alpha_modes.first().copied().ok_or_else(|| {
                BackendError::UnsupportedSurface("surface reports no alpha modes".to_string())
            })?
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

        // One shared FontSystem for the renderer and the measurer:
        // core layout measures with the same font/shaping as the one
        // that draws the glyphs. If there are no system
        // fonts, the measurer falls back to the core approximation.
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

        Ok(Self {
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
            fatal,
            window,
        })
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

    fn take_fatal(&self) -> Option<BackendError> {
        self.fatal.lock().ok().and_then(|mut slot| slot.take())
    }

    /// Acquires a surface texture, applying the recovery policy:
    /// outdated/lost surfaces are reconfigured/recreated and
    /// acquisition is retried once. Returns the texture plus
    /// whether to reconfigure after presenting, or the outcome
    /// that ends the frame attempt. No input is consumed here.
    fn acquire_frame(&mut self) -> Result<(wgpu::SurfaceTexture, bool), FrameOutcome> {
        let mut retried = false;
        loop {
            let (status, frame) = match self.surface.get_current_texture() {
                wgpu::CurrentSurfaceTexture::Success(frame) => {
                    (SurfaceStatus::Success, Some(frame))
                }
                wgpu::CurrentSurfaceTexture::Suboptimal(frame) => {
                    (SurfaceStatus::Suboptimal, Some(frame))
                }
                wgpu::CurrentSurfaceTexture::Timeout => (SurfaceStatus::Timeout, None),
                wgpu::CurrentSurfaceTexture::Occluded => (SurfaceStatus::Occluded, None),
                wgpu::CurrentSurfaceTexture::Outdated => (SurfaceStatus::Outdated, None),
                wgpu::CurrentSurfaceTexture::Lost => (SurfaceStatus::Lost, None),
                wgpu::CurrentSurfaceTexture::Validation => (SurfaceStatus::Validation, None),
            };
            match surface_action(status) {
                SurfaceAction::Present { reconfigure_after } => {
                    let frame = frame.expect("present action carries a texture");
                    return Ok((frame, reconfigure_after));
                }
                SurfaceAction::ReconfigureAndRetry if !retried => {
                    retried = true;
                    self.surface.configure(&self.device, &self.surface_config);
                }
                SurfaceAction::RecreateAndRetry if !retried => {
                    retried = true;
                    match self.instance.create_surface(self.window.clone()) {
                        Ok(surface) => {
                            self.surface = surface;
                            self.surface.configure(&self.device, &self.surface_config);
                        }
                        Err(error) => {
                            return Err(FrameOutcome::Fatal(BackendError::Surface(error)));
                        }
                    }
                }
                SurfaceAction::Fail => {
                    // Prefer the detailed uncaptured-error message
                    // when wgpu reported one.
                    let error = self.take_fatal().unwrap_or_else(|| {
                        BackendError::Validation(
                            "surface texture acquisition failed validation".to_string(),
                        )
                    });
                    return Err(FrameOutcome::Fatal(error));
                }
                // Wait, or a recovery retry that still could not
                // acquire: skip this frame, hold the input.
                _ => return Err(FrameOutcome::Skipped),
            }
        }
    }

    fn draw_frame(&mut self, ui: &mut dyn FnMut(&mut FoxGui), config: &AppConfig) -> FrameOutcome {
        if let Some(error) = self.take_fatal() {
            return FrameOutcome::Fatal(error);
        }

        // Window geometry is the source of truth; sync it
        // every frame so scale/resize changes never go stale.
        let physical = self.window.inner_size();
        if physical.width == 0 || physical.height == 0 {
            // Minimized (or not yet sized): nothing can be
            // presented; hold input and let the caller back off.
            return FrameOutcome::Skipped;
        }
        let scale = self.window.scale_factor() as f32;
        self.input
            .set_window_geometry(physical.width, physical.height, scale);
        if physical.width != self.surface_config.width
            || physical.height != self.surface_config.height
        {
            self.resize(physical.width, physical.height);
        }

        // Acquire BEFORE running the UI: if the frame cannot be
        // presented, the closure never runs and accumulated input
        // stays in the accumulator for the next presented frame.
        let (frame, reconfigure_after) = match self.acquire_frame() {
            Ok(acquired) => acquired,
            Err(outcome) => return outcome,
        };

        let now = Instant::now();
        let delta = now.duration_since(self.last_frame).as_secs_f32();
        self.last_frame = now;

        let input = self.input.take_input(delta);
        self.gui.begin_frame(input);
        ui(&mut self.gui);
        let draw_data = self.gui.end_frame();
        // The core requests a cursor shape (window edge resize, text
        // I-beam); the backend applies it to the system cursor.
        self.window.set_cursor(match draw_data.mouse_cursor {
            MouseCursor::Text => CursorIcon::Text,
            MouseCursor::ResizeHorizontal => CursorIcon::EwResize,
            MouseCursor::ResizeVertical => CursorIcon::NsResize,
            MouseCursor::ResizeDiagonal => CursorIcon::NwseResize,
            _ => CursorIcon::Default,
        });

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
        // Hand the draw-list buffer back so the next frame reuses its
        // capacity instead of allocating a fresh one.
        self.gui.recycle_draw_data(draw_data);
        self.frames_drawn += 1;
        if reconfigure_after {
            self.surface.configure(&self.device, &self.surface_config);
        }
        FrameOutcome::Presented
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn surface_status_policy() {
        assert_eq!(
            surface_action(SurfaceStatus::Success),
            SurfaceAction::Present {
                reconfigure_after: false
            }
        );
        assert_eq!(
            surface_action(SurfaceStatus::Suboptimal),
            SurfaceAction::Present {
                reconfigure_after: true
            }
        );
        assert_eq!(
            surface_action(SurfaceStatus::Outdated),
            SurfaceAction::ReconfigureAndRetry
        );
        assert_eq!(
            surface_action(SurfaceStatus::Lost),
            SurfaceAction::RecreateAndRetry
        );
        assert_eq!(surface_action(SurfaceStatus::Timeout), SurfaceAction::Wait);
        assert_eq!(surface_action(SurfaceStatus::Occluded), SurfaceAction::Wait);
        assert_eq!(
            surface_action(SurfaceStatus::Validation),
            SurfaceAction::Fail
        );
    }

    #[test]
    fn backoff_doubles_caps_and_resets() {
        let mut backoff = FrameBackoff::default();
        assert_eq!(backoff.skip(), Duration::from_millis(16));
        assert_eq!(backoff.skip(), Duration::from_millis(32));
        assert_eq!(backoff.skip(), Duration::from_millis(64));
        assert_eq!(backoff.skip(), Duration::from_millis(128));
        assert_eq!(backoff.skip(), Duration::from_millis(250));
        assert_eq!(backoff.skip(), Duration::from_millis(250));
        backoff.reset();
        assert_eq!(backoff.skip(), Duration::from_millis(16));
    }

    #[test]
    fn backend_error_display_and_source() {
        use std::error::Error as _;

        let lost = BackendError::DeviceLost {
            reason: wgpu::DeviceLostReason::Unknown,
            message: "driver reset".to_string(),
        };
        assert!(lost.to_string().contains("driver reset"));
        assert!(lost.source().is_none());

        let validation = BackendError::Validation("bad texture".to_string());
        assert!(validation.to_string().contains("bad texture"));

        let unsupported = BackendError::UnsupportedSurface("no formats".to_string());
        assert!(unsupported.to_string().contains("no formats"));

        // BackendError itself is a proper std error.
        let boxed: Box<dyn std::error::Error> = Box::new(validation);
        assert!(boxed.to_string().contains("validation"));
    }
}

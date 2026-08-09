//! Interactive two-window GPU Slug scene for the Windows demo command.
//!
//! Each window owns a native backend swapchain. Camera constants are uploaded
//! every tick; Slug curve/band buffers are retained on the GPU and evaluated by
//! the backend compute shader at swapchain resolution.

#![expect(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::large_enum_variant,
    clippy::missing_errors_doc,
    reason = "The camera converts bounded input deltas and physical window dimensions."
)]

use crate::gpu_demo::DemoCaptureResult;
use crate::gpu_demo::DemoGlyphData;
use crate::gpu_demo::DemoGpuFrame;
use crate::gpu_demo::DirectXRenderer;
use crate::gpu_demo::GpuCamera;
use crate::gpu_demo::VulkanRenderer;
use crate::gpu_demo::save_demo_capture;
use crate::slug::SlugFontMetrics;
use eyre::Context;
use eyre::Result;
use facet::Facet;
use std::collections::HashSet;
use std::path::PathBuf;
use std::time::Duration;
use std::time::Instant;
use teamy_cancellation::CancellationToken;
use winit::application::ApplicationHandler;
use winit::dpi::PhysicalPosition;
use winit::dpi::PhysicalSize;
use winit::event::ElementState;
use winit::event::KeyEvent;
use winit::event::MouseButton;
use winit::event::WindowEvent;
use winit::event_loop::ActiveEventLoop;
use winit::event_loop::ControlFlow;
use winit::event_loop::EventLoop;
use winit::keyboard::KeyCode;
use winit::keyboard::PhysicalKey;
use winit::window::Window;
use winit::window::WindowId;

const INITIAL_WINDOW_WIDTH: u32 = 800;
const INITIAL_WINDOW_HEIGHT: u32 = 600;
const FRAME_INTERVAL: Duration = Duration::from_millis(8);

/// Run the interactive demo until either backend window closes.
pub fn run(
    cancellation_token: &CancellationToken,
    capture_dir: Option<PathBuf>,
    capture_frames: u32,
) -> Result<Option<DemoCaptureSummary>> {
    let event_loop = EventLoop::new().wrap_err("failed to create the demo event loop")?;
    event_loop.set_control_flow(ControlFlow::WaitUntil(Instant::now() + FRAME_INTERVAL));
    let mut application =
        DemoApplication::new(cancellation_token.clone(), capture_dir, capture_frames);
    event_loop
        .run_app(&mut application)
        .wrap_err("the demo event loop failed")?;
    application.finish()
}

/// Summary returned after one or more synchronized two-backend captures.
#[derive(Debug, Facet)]
pub struct DemoCaptureSummary {
    pub capture_dir: String,
    pub frames: u32,
    pub max_channel_delta: u8,
    pub mean_channel_delta: f32,
    pub mismatched_pixels: u64,
    pub pixels: u64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Vec3 {
    x: f32,
    y: f32,
    z: f32,
}

impl Vec3 {
    const ZERO: Self = Self::new(0.0, 0.0, 0.0);

    const fn new(x: f32, y: f32, z: f32) -> Self {
        Self { x, y, z }
    }

    fn dot(self, other: Self) -> f32 {
        self.x * other.x + self.y * other.y + self.z * other.z
    }

    fn length(self) -> f32 {
        self.dot(self).sqrt()
    }

    fn normalized(self) -> Self {
        let length = self.length();
        if length > f32::EPSILON {
            Self::new(self.x / length, self.y / length, self.z / length)
        } else {
            Self::ZERO
        }
    }
}

impl std::ops::Add for Vec3 {
    type Output = Self;

    fn add(self, rhs: Self) -> Self::Output {
        Self::new(self.x + rhs.x, self.y + rhs.y, self.z + rhs.z)
    }
}

impl std::ops::AddAssign for Vec3 {
    fn add_assign(&mut self, rhs: Self) {
        *self = *self + rhs;
    }
}

impl std::ops::Mul<f32> for Vec3 {
    type Output = Self;

    fn mul(self, rhs: f32) -> Self::Output {
        Self::new(self.x * rhs, self.y * rhs, self.z * rhs)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Camera {
    position: Vec3,
    yaw: f32,
    pitch: f32,
}

impl Default for Camera {
    fn default() -> Self {
        Self {
            position: Vec3::new(0.0, 0.1, 6.8),
            yaw: 0.0,
            pitch: 0.0,
        }
    }
}

impl Camera {
    fn forward(self) -> Vec3 {
        let cos_pitch = self.pitch.cos();
        Vec3::new(
            self.yaw.sin() * cos_pitch,
            self.pitch.sin(),
            -self.yaw.cos() * cos_pitch,
        )
        .normalized()
    }

    fn right(self) -> Vec3 {
        Vec3::new(self.yaw.cos(), 0.0, self.yaw.sin()).normalized()
    }

    fn up(self) -> Vec3 {
        let forward = self.forward();
        let right = self.right();
        Vec3::new(
            right.y * forward.z - right.z * forward.y,
            right.z * forward.x - right.x * forward.z,
            right.x * forward.y - right.y * forward.x,
        )
        .normalized()
    }

    fn gpu(self) -> GpuCamera {
        let forward = self.forward();
        let right = self.right();
        let up = self.up();
        GpuCamera {
            position: [self.position.x, self.position.y, self.position.z],
            forward: [forward.x, forward.y, forward.z],
            right: [right.x, right.y, right.z],
            up: [up.x, up.y, up.z],
        }
    }

    fn look(&mut self, delta_x: f32, delta_y: f32) {
        self.yaw += delta_x * 0.003;
        self.pitch = (self.pitch - delta_y * 0.003).clamp(-1.45, 1.45);
    }

    fn move_by(&mut self, keys: &HashSet<KeyCode>, seconds: f32) {
        let forward = Vec3::new(self.yaw.sin(), 0.0, -self.yaw.cos());
        let right = self.right();
        let mut direction = Vec3::ZERO;
        if keys.contains(&KeyCode::KeyW) {
            direction += forward;
        }
        if keys.contains(&KeyCode::KeyS) {
            direction += forward * -1.0;
        }
        if keys.contains(&KeyCode::KeyD) {
            direction += right;
        }
        if keys.contains(&KeyCode::KeyA) {
            direction += right * -1.0;
        }
        if keys.contains(&KeyCode::Space) {
            direction.y += 1.0;
        }
        if keys.contains(&KeyCode::ControlLeft) || keys.contains(&KeyCode::ControlRight) {
            direction.y -= 1.0;
        }
        if direction.length() > f32::EPSILON {
            self.position += direction.normalized() * (seconds * 3.5);
        }
    }
}

#[derive(Clone, Copy, Debug, Default)]
struct FpsStats {
    fps: f32,
    frame_ms: f32,
}

#[derive(Debug)]
struct FpsCounter {
    sample_start: Instant,
    frames: u32,
    stats: FpsStats,
}

impl FpsCounter {
    fn new() -> Self {
        Self {
            sample_start: Instant::now(),
            frames: 0,
            stats: FpsStats::default(),
        }
    }

    fn stats(&self) -> FpsStats {
        self.stats
    }

    fn record(&mut self, frame_time: Duration) {
        self.frames = self.frames.saturating_add(1);
        self.stats.frame_ms = frame_time.as_secs_f32() * 1000.0;
        let elapsed = self.sample_start.elapsed();
        if elapsed >= Duration::from_millis(500) {
            self.stats.fps = self.frames as f32 / elapsed.as_secs_f32();
            self.frames = 0;
            self.sample_start = Instant::now();
        }
    }
}

enum BackendRenderer {
    Vulkan(VulkanRenderer),
    DirectX(DirectXRenderer),
}

impl std::fmt::Debug for BackendRenderer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Vulkan(renderer) => f.debug_tuple("Vulkan").field(renderer).finish(),
            Self::DirectX(renderer) => f.debug_tuple("DirectX").field(renderer).finish(),
        }
    }
}

impl BackendRenderer {
    fn render(
        &mut self,
        window: &Window,
        camera: GpuCamera,
        metrics: SlugFontMetrics,
        capture: bool,
    ) -> Result<Option<DemoGpuFrame>> {
        match self {
            Self::Vulkan(renderer) if capture => renderer
                .render_and_capture(window, camera, metrics)
                .map(Some),
            Self::DirectX(renderer) if capture => renderer
                .render_and_capture(window, camera, metrics)
                .map(Some),
            Self::Vulkan(renderer) => renderer.render(window, camera, metrics).map(|()| None),
            Self::DirectX(renderer) => renderer.render(window, camera, metrics).map(|()| None),
        }
    }
}

struct WindowPane {
    window: Window,
    renderer: BackendRenderer,
    title: &'static str,
}

struct DemoApplication {
    cancellation_token: CancellationToken,
    windows: Vec<WindowPane>,
    glyph_metrics: SlugFontMetrics,
    camera: Camera,
    keys: HashSet<KeyCode>,
    right_mouse: bool,
    last_cursor: Option<PhysicalPosition<f64>>,
    last_tick: Instant,
    fps: FpsCounter,
    failure: Option<String>,
    capture_dir: Option<PathBuf>,
    capture_frames: u32,
    captures: Vec<DemoCaptureResult>,
}

impl DemoApplication {
    fn new(
        cancellation_token: CancellationToken,
        capture_dir: Option<PathBuf>,
        capture_frames: u32,
    ) -> Self {
        Self {
            cancellation_token,
            windows: Vec::new(),
            glyph_metrics: SlugFontMetrics {
                units_per_em: 1000,
                ascender: 800.0,
                descender: -200.0,
            },
            camera: Camera::default(),
            keys: HashSet::new(),
            right_mouse: false,
            last_cursor: None,
            last_tick: Instant::now(),
            fps: FpsCounter::new(),
            failure: None,
            capture_dir,
            capture_frames,
            captures: Vec::new(),
        }
    }

    fn finish(self) -> Result<Option<DemoCaptureSummary>> {
        if let Some(failure) = self.failure {
            return Err(eyre::eyre!(failure));
        }
        let Some(capture_dir) = self.capture_dir else {
            return Ok(None);
        };
        if self.captures.len() < self.capture_frames as usize {
            return Err(eyre::eyre!(
                "demo ended after {} of {} requested captures",
                self.captures.len(),
                self.capture_frames
            ));
        }
        let mut max_channel_delta = 0_u8;
        let mut mean_channel_delta = 0.0_f32;
        let mut mismatched_pixels = 0_u64;
        let mut pixels = 0_u64;
        for capture in &self.captures {
            max_channel_delta = max_channel_delta.max(capture.comparison.max_channel_delta);
            mean_channel_delta += capture.comparison.mean_channel_delta;
            mismatched_pixels += capture.comparison.mismatched_pixels;
            pixels += capture.comparison.pixels;
        }
        mean_channel_delta /= self.captures.len() as f32;
        Ok(Some(DemoCaptureSummary {
            capture_dir: capture_dir.display().to_string(),
            frames: self.captures.len() as u32,
            max_channel_delta,
            mean_channel_delta,
            mismatched_pixels,
            pixels,
        }))
    }

    fn fail(&mut self, error: impl std::fmt::Display, event_loop: &ActiveEventLoop) {
        if self.failure.is_none() {
            self.failure = Some(error.to_string());
        }
        event_loop.exit();
    }

    fn initialize(&mut self, event_loop: &ActiveEventLoop) -> Result<()> {
        if !self.windows.is_empty() {
            return Ok(());
        }
        let glyphs = DemoGlyphData::new()?;
        self.glyph_metrics = glyphs.metrics;
        let vulkan_window = event_loop
            .create_window(
                Window::default_attributes()
                    .with_title("Teamy-Slug — ash/Vulkan")
                    .with_position(PhysicalPosition::new(40, 40))
                    .with_inner_size(PhysicalSize::new(
                        INITIAL_WINDOW_WIDTH,
                        INITIAL_WINDOW_HEIGHT,
                    )),
            )
            .wrap_err("failed to create the Vulkan demo window")?;
        let vulkan_renderer = VulkanRenderer::new(&vulkan_window, &glyphs)
            .wrap_err("failed to initialize the Vulkan GPU demo renderer")?;
        let directx_window = event_loop
            .create_window(
                Window::default_attributes()
                    .with_title("Teamy-Slug — Direct3D 12")
                    .with_position(PhysicalPosition::new(860, 40))
                    .with_inner_size(PhysicalSize::new(
                        INITIAL_WINDOW_WIDTH,
                        INITIAL_WINDOW_HEIGHT,
                    )),
            )
            .wrap_err("failed to create the Direct3D 12 demo window")?;
        let directx_renderer = DirectXRenderer::new(&directx_window, &glyphs)
            .wrap_err("failed to initialize the Direct3D 12 GPU demo renderer")?;
        self.windows = vec![
            WindowPane {
                window: vulkan_window,
                renderer: BackendRenderer::Vulkan(vulkan_renderer),
                title: "ASH / VULKAN",
            },
            WindowPane {
                window: directx_window,
                renderer: BackendRenderer::DirectX(directx_renderer),
                title: "DIRECTX 12",
            },
        ];
        Ok(())
    }

    fn pane_index(&self, window_id: WindowId) -> Option<usize> {
        self.windows
            .iter()
            .position(|pane| pane.window.id() == window_id)
    }

    fn redraw_index(
        &mut self,
        index: usize,
        event_loop: &ActiveEventLoop,
        stats: FpsStats,
        capture: bool,
    ) -> Option<DemoGpuFrame> {
        let result = {
            let pane = &mut self.windows[index];
            pane.renderer
                .render(&pane.window, self.camera.gpu(), self.glyph_metrics, capture)
        };
        let frame = match result {
            Ok(frame) => frame,
            Err(error) => {
                self.fail(error, event_loop);
                return None;
            }
        };
        let pane = &self.windows[index];
        pane.window.set_title(&format!(
            "Teamy-Slug — {} | GPU | {:.0} FPS | {:.1} ms",
            pane.title, stats.fps, stats.frame_ms
        ));
        frame
    }

    fn redraw(&mut self, window_id: WindowId, event_loop: &ActiveEventLoop, stats: FpsStats) {
        let Some(index) = self.pane_index(window_id) else {
            return;
        };
        let _ = self.redraw_index(index, event_loop, stats, false);
    }

    fn capture_frame(&mut self, event_loop: &ActiveEventLoop, frames: &[Option<DemoGpuFrame>; 2]) {
        let Some(directory) = self.capture_dir.as_ref() else {
            return;
        };
        let (Some(vulkan), Some(directx)) = (&frames[0], &frames[1]) else {
            self.fail("capture expected one frame from each backend", event_loop);
            return;
        };
        match save_demo_capture(directory, self.captures.len() as u32, vulkan, directx) {
            Ok(result) => self.captures.push(result),
            Err(error) => self.fail(error, event_loop),
        }
    }

    fn redraw_all(&mut self, event_loop: &ActiveEventLoop) {
        let stats = self.fps.stats();
        let frame_start = Instant::now();
        let capture =
            self.capture_dir.is_some() && self.captures.len() < self.capture_frames as usize;
        let mut frames = [None, None];
        let indices = (0..self.windows.len()).collect::<Vec<_>>();
        for index in indices {
            let frame = self.redraw_index(index, event_loop, stats, capture);
            if capture && index < frames.len() {
                frames[index] = frame;
            }
            if self.failure.is_some() {
                break;
            }
        }
        if capture && self.failure.is_none() {
            self.capture_frame(event_loop, &frames);
        }
        if self.failure.is_none() {
            self.fps.record(frame_start.elapsed());
        }
    }
}

impl ApplicationHandler for DemoApplication {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if let Err(error) = self.initialize(event_loop) {
            self.fail(error, event_loop);
        }
    }

    fn window_event(
        &mut self,
        event_loop: &ActiveEventLoop,
        window_id: WindowId,
        event: WindowEvent,
    ) {
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::RedrawRequested => self.redraw(window_id, event_loop, self.fps.stats()),
            WindowEvent::CursorMoved { position, .. } => {
                if self.right_mouse
                    && let Some(previous) = self.last_cursor
                {
                    self.camera.look(
                        (position.x - previous.x) as f32,
                        (position.y - previous.y) as f32,
                    );
                }
                self.last_cursor = Some(position);
            }
            WindowEvent::MouseInput {
                state,
                button: MouseButton::Right,
                ..
            } => {
                self.right_mouse = state == ElementState::Pressed;
                if !self.right_mouse {
                    self.last_cursor = None;
                }
            }
            WindowEvent::KeyboardInput {
                event:
                    KeyEvent {
                        physical_key: PhysicalKey::Code(code),
                        state,
                        ..
                    },
                ..
            } => {
                if code == KeyCode::Escape && state == ElementState::Pressed {
                    event_loop.exit();
                    return;
                }
                match state {
                    ElementState::Pressed => {
                        self.keys.insert(code);
                    }
                    ElementState::Released => {
                        self.keys.remove(&code);
                    }
                }
            }
            _ => {}
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        if self.cancellation_token.is_cancelled() {
            event_loop.exit();
            return;
        }
        let now = Instant::now();
        let elapsed = now.saturating_duration_since(self.last_tick);
        self.last_tick = now;
        self.camera
            .move_by(&self.keys, elapsed.as_secs_f32().min(0.1));
        self.redraw_all(event_loop);
        event_loop.set_control_flow(ControlFlow::WaitUntil(now + FRAME_INTERVAL));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn camera_starts_facing_the_wall() {
        let camera = Camera::default();
        assert!(camera.forward().z < -0.99);
        assert!(camera.forward().x.abs() < 0.01);
    }

    #[test]
    fn camera_look_changes_heading_and_clamps_pitch() {
        let mut camera = Camera::default();
        camera.look(100.0, -10_000.0);
        assert!(camera.yaw > 0.2);
        assert!((camera.pitch - 1.45).abs() < f32::EPSILON);
        camera.look(0.0, 20_000.0);
        assert!((camera.pitch + 1.45).abs() < f32::EPSILON);
    }

    #[test]
    fn camera_wasd_movement_is_local_to_heading() {
        let mut camera = Camera::default();
        let mut keys = HashSet::new();
        keys.insert(KeyCode::KeyW);
        camera.move_by(&keys, 1.0);
        assert!(camera.position.z < 6.8);
        assert!(camera.position.x.abs() < 0.01);
    }
}

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod config;
mod i18n;
mod minecraft;
mod net;
mod sw_render;
mod ui;

use config::APP_NAME;
use egui::{Color32, ViewportCommand};
use std::num::NonZeroU32;
use std::sync::Arc;
use std::time::{Duration, Instant};
use sw_render::SwRenderer;
use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::WindowEvent;
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop, EventLoopProxy};
use winit::window::{Icon, Window, WindowAttributes, WindowId};

pub(crate) enum UserEvent {
    Repaint(Duration),
    SetWindowVisible(bool),
}

struct Runner {
    window: Option<Arc<Window>>,
    _sb_ctx: Option<softbuffer::Context<Arc<Window>>>,
    surface: Option<softbuffer::Surface<Arc<Window>, Arc<Window>>>,
    egui_ctx: egui::Context,
    egui_state: Option<egui_winit::State>,
    sw: SwRenderer,
    app: Option<ui::SklApp>,
    next_repaint: Option<Instant>,
    proxy: EventLoopProxy<UserEvent>,
}

impl Runner {
    fn new(proxy: EventLoopProxy<UserEvent>) -> Self {
        let egui_ctx = egui::Context::default();
        let p = proxy.clone();
        egui_ctx.set_request_repaint_callback(move |info| {
            let _ = p.send_event(UserEvent::Repaint(info.delay));
        });
        Self {
            window: None,
            _sb_ctx: None,
            surface: None,
            egui_ctx,
            egui_state: None,
            sw: SwRenderer::new(),
            app: None,
            next_repaint: None,
            proxy,
        }
    }
}

impl ApplicationHandler<UserEvent> for Runner {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }
        let mut attrs = WindowAttributes::default()
            .with_title(APP_NAME)
            .with_inner_size(LogicalSize::new(820.0, 720.0))
            .with_min_inner_size(LogicalSize::new(560.0, 680.0));

        if let Some((rgba, w, h)) = ui::load_icon_rgba() {
            if let Ok(icon) = Icon::from_rgba(rgba, w, h) {
                attrs = attrs.with_window_icon(Some(icon));
            }
        }

        let window = Arc::new(
            event_loop
                .create_window(attrs)
                .expect("Failed to create window"),
        );
        let sb_ctx =
            softbuffer::Context::new(window.clone()).expect("Failed to create softbuffer context");
        let surface = softbuffer::Surface::new(&sb_ctx, window.clone())
            .expect("Failed to create softbuffer surface");

        let egui_state = egui_winit::State::new(
            self.egui_ctx.clone(),
            egui::ViewportId::ROOT,
            &window,
            Some(window.scale_factor() as f32),
            None,
            None,
        );

        let app = ui::SklApp::new(&self.egui_ctx, self.proxy.clone());

        self.window = Some(window.clone());
        self._sb_ctx = Some(sb_ctx);
        self.surface = Some(surface);
        self.egui_state = Some(egui_state);
        self.app = Some(app);
        let _ = self.proxy.send_event(UserEvent::Repaint(Duration::ZERO));
        window.request_redraw();
    }

    fn user_event(&mut self, _event_loop: &ActiveEventLoop, event: UserEvent) {
        match event {
            UserEvent::Repaint(delay) => {
                if delay.is_zero() {
                    if let Some(w) = &self.window {
                        w.request_redraw();
                    }
                } else {
                    // Don't repaint immediately: egui asked for a delayed
                    // repaint (animation etc.). Schedule it and let the event
                    // loop sleep until then.
                    let at = Instant::now() + delay;
                    self.next_repaint = Some(match self.next_repaint {
                        Some(current) => current.min(at),
                        None => at,
                    });
                }
            }
            UserEvent::SetWindowVisible(visible) => {
                if let Some(w) = &self.window {
                    w.set_visible(visible);
                    if visible {
                        w.focus_window();
                        w.request_redraw();
                    }
                }
            }
        }
    }

    fn window_event(
        &mut self,
        event_loop: &ActiveEventLoop,
        _window_id: WindowId,
        event: WindowEvent,
    ) {
        let (Some(window), Some(egui_state), Some(app), Some(surface)) = (
            self.window.as_ref(),
            self.egui_state.as_mut(),
            self.app.as_mut(),
            self.surface.as_mut(),
        ) else {
            return;
        };

        if matches!(event, WindowEvent::CloseRequested) {
            event_loop.exit();
            return;
        }

        let resp = egui_state.on_window_event(window, &event);
        // egui-winit reports `repaint: true` for `RedrawRequested` as well.
        // Requesting another redraw here makes the window repaint in a
        // continuous loop and burns CPU even while the launcher is idle.
        // Only events that carry new input need to schedule a repaint.
        if resp.repaint && !matches!(event, WindowEvent::RedrawRequested) {
            window.request_redraw();
        }

        if let WindowEvent::RedrawRequested = event {
            let raw_input = egui_state.take_egui_input(window);
            let full_output = self.egui_ctx.run(raw_input, |ctx| {
                app.update(ctx);
            });

            egui_state.handle_platform_output(window, full_output.platform_output);
            self.sw.update_textures(&full_output.textures_delta);

            if let Some(vp) = full_output.viewport_output.get(&egui::ViewportId::ROOT) {
                for cmd in &vp.commands {
                    match cmd {
                        ViewportCommand::Visible(vis) => window.set_visible(*vis),
                        ViewportCommand::Focus => window.focus_window(),
                        ViewportCommand::Close => event_loop.exit(),
                        _ => {}
                    }
                }
                if vp.repaint_delay.is_zero() {
                    self.next_repaint = Some(Instant::now());
                } else if vp.repaint_delay.as_secs() < 3600 {
                    self.next_repaint = Some(Instant::now() + vp.repaint_delay);
                } else {
                    self.next_repaint = None;
                }
            }

            let size = window.inner_size();
            if size.width > 0 && size.height > 0 {
                if let (Some(nz_w), Some(nz_h)) =
                    (NonZeroU32::new(size.width), NonZeroU32::new(size.height))
                {
                    if surface.resize(nz_w, nz_h).is_ok() {
                        if let Ok(mut buf) = surface.buffer_mut() {
                            let primitives = self
                                .egui_ctx
                                .tessellate(full_output.shapes, full_output.pixels_per_point);
                            self.sw.render(
                                &primitives,
                                full_output.pixels_per_point,
                                &mut buf,
                                size.width as usize,
                                size.height as usize,
                                Color32::from_rgb(16, 16, 22),
                            );
                            let _ = buf.present();
                        }
                    }
                }
            }
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        if let Some(t) = self.next_repaint {
            let now = Instant::now();
            if now >= t {
                if let Some(w) = &self.window {
                    w.request_redraw();
                }
                self.next_repaint = None;
            } else {
                event_loop.set_control_flow(ControlFlow::WaitUntil(t));
                return;
            }
        }
        event_loop.set_control_flow(ControlFlow::Wait);
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    if std::env::args().any(|a| a == "--check") {
        println!("ok");
        return Ok(());
    }

    let event_loop = EventLoop::<UserEvent>::with_user_event().build()?;
    let proxy = event_loop.create_proxy();
    let mut runner = Runner::new(proxy);
    event_loop.run_app(&mut runner)?;
    Ok(())
}

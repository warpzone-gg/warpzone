//! A window and a software frame: one code path for Linux and Android.

use std::num::NonZeroU32;
use std::rc::Rc;
use warpzone_kit::settings::{self, DisplayMode};
use winit::application::ApplicationHandler;
use winit::event::{ElementState, KeyEvent, WindowEvent};
use winit::event_loop::{ActiveEventLoop, EventLoopBuilder};
use winit::keyboard::{Key, NamedKey};
use winit::window::{Fullscreen, Window, WindowId};

/// What exists while the app has a surface: Android takes it away when the app
/// goes to the background and gives a new one when it comes back.
struct Shown {
    window: Rc<Window>,
    surface: softbuffer::Surface<Rc<Window>, Rc<Window>>,
}

#[derive(Default)]
struct App {
    shown: Option<Shown>,
}

impl App {
    fn draw(&mut self) {
        let Some(s) = &mut self.shown else { return };
        let size = s.window.inner_size();
        let (Some(w), Some(h)) = (NonZeroU32::new(size.width), NonZeroU32::new(size.height)) else { return };
        if s.surface.resize(w, h).is_err() {
            return;
        }
        let Ok(mut frame) = s.surface.buffer_mut() else { return };
        crate::title::draw(&mut frame, size.width as usize, size.height as usize);
        let _ = frame.present();
    }
}

impl ApplicationHandler for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        let mut attributes = Window::default_attributes().with_title(warpzone_kit::i18n::text("game-title"));
        if settings::common().display != DisplayMode::Windowed {
            attributes = attributes.with_fullscreen(Some(Fullscreen::Borderless(None)));
        }
        let window = match event_loop.create_window(attributes) {
            Ok(w) => Rc::new(w),
            Err(e) => {
                eprintln!("no window: {e}");
                return event_loop.exit();
            }
        };
        let surface = softbuffer::Context::new(window.clone()).and_then(|c| softbuffer::Surface::new(&c, window.clone()));
        match surface {
            Ok(surface) => self.shown = Some(Shown { window, surface }),
            Err(e) => {
                eprintln!("no surface: {e}");
                event_loop.exit();
            }
        }
    }

    fn suspended(&mut self, _: &ActiveEventLoop) {
        self.shown = None;
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::KeyboardInput {
                event: KeyEvent { logical_key: Key::Named(NamedKey::Escape | NamedKey::GoBack), state: ElementState::Pressed, .. },
                ..
            } => event_loop.exit(),
            WindowEvent::Resized(_) | WindowEvent::RedrawRequested => self.draw(),
            _ => {}
        }
    }
}

pub fn run(mut builder: EventLoopBuilder<()>) {
    let event_loop = match builder.build() {
        Ok(e) => e,
        Err(e) => {
            eprintln!("no display: {e}");
            std::process::exit(1);
        }
    };
    if let Err(e) = event_loop.run_app(&mut App::default()) {
        eprintln!("{e}");
    }
}

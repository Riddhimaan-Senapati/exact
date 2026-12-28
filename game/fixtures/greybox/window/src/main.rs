#![forbid(unsafe_code)]
mod game;
mod hud;

use exact_game_hosted::exact_game_host::Event;
use exact_gpu_device::{Device, Size};
use exact_gpu_vulkan::{SurfacePlatform, VulkanDevice};
use exact_windows::{Held, Input};
use game::{CAPS, Game, PERIOD, SURFACE};
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime};
use winit::{
    application::ApplicationHandler,
    dpi::PhysicalSize,
    event::{ElementState, MouseButton, WindowEvent},
    event_loop::{ActiveEventLoop, ControlFlow, EventLoop},
    keyboard::{KeyCode, PhysicalKey},
    window::{Window, WindowId},
};

fn main() {
    let mut app = App(None);
    EventLoop::new().unwrap().run_app(&mut app).unwrap();
}

struct App(Option<Host>);

impl ApplicationHandler for App {
    fn resumed(&mut self, events: &ActiveEventLoop) {
        if self.0.is_some() {
            return;
        }
        let attrs = Window::default_attributes()
            .with_title("Grey Box · F2 detaches")
            .with_inner_size(PhysicalSize::new(960, 540))
            .with_min_inner_size(PhysicalSize::new(320, 180));
        let window = Arc::new(events.create_window(attrs).unwrap());
        // winit lends its Win32 handle only on the window's own thread.
        self.0 = Some(Host::open(window).unwrap());
    }

    fn window_event(&mut self, events: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        if matches!(event, WindowEvent::CloseRequested) {
            if let Some(mut host) = self.0.take() {
                host.detach(host.epoch + host.start.elapsed().as_nanos() as u64)
                    .unwrap();
            }
            events.exit();
        } else if let Some(host) = self.0.as_mut() {
            host.event(event);
        }
    }

    fn about_to_wait(&mut self, events: &ActiveEventLoop) {
        if let Some(host) = self.0.as_mut() {
            host.pump().unwrap();
            events.set_control_flow(ControlFlow::WaitUntil(host.next));
        }
    }
}

struct Host {
    device: VulkanDevice,
    window: Arc<Window>,
    game: Game,
    start: Instant,
    epoch: u64,
    next: Instant,
    callbacks: u64,
    attached: Option<Size>,
    cursor: (i32, i32),
    detached: bool,
    visible: bool,
    dirty: bool,
}

impl Host {
    fn open(window: Arc<Window>) -> Result<Self, String> {
        let start = Instant::now();
        let epoch = SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .unwrap()
            .as_nanos() as u64;
        let platform = if cfg!(windows) {
            SurfacePlatform::Win32
        } else {
            SurfacePlatform::Xlib
        };
        let mut device = VulkanDevice::with_surfaces(CAPS, false, platform)?;
        let game = Game::new(device.generation(), &mut |bytes| {
            device.register_manifest(bytes)
        });

        Ok(Self {
            device,
            window,
            game,
            start,
            epoch,
            next: start,
            callbacks: 0,
            attached: None,
            cursor: (-1, -1),
            detached: false,
            visible: true,
            dirty: true,
        })
    }

    fn event(&mut self, event: WindowEvent) {
        let now = self.start.elapsed().as_nanos() as u64;
        let wall = self.epoch + now;
        let paused = self.game.hud.paused();
        match event {
            WindowEvent::Occluded(value) => self.visible = !value,
            WindowEvent::Focused(false) if self.attached.is_some() => {
                self.game.hide(wall);
                self.game.state(Event::Show, wall);
            }
            WindowEvent::RedrawRequested => self.dirty = true,
            WindowEvent::KeyboardInput {
                event,
                is_synthetic: false,
                ..
            } if !event.repeat => {
                let down = event.state == ElementState::Pressed;
                if let PhysicalKey::Code(code) = event.physical_key {
                    match code {
                        KeyCode::F2 if down => {
                            self.detached = !self.detached;
                            if self.detached {
                                self.detach(wall).unwrap();
                            }
                            self.window.set_title(if self.detached {
                                "Grey Box · Detached · F2 returns"
                            } else {
                                "Grey Box · F2 detaches"
                            });
                        }
                        _ if self.attached.is_none() => (),
                        KeyCode::Tab | KeyCode::Enter if down => {
                            let key = if code == KeyCode::Tab { "Tab" } else { "Enter" };
                            self.game
                                .control(Input::Stroke(key, Held::default(), false), wall);
                            self.dirty = true;
                        }
                        KeyCode::KeyW
                        | KeyCode::KeyA
                        | KeyCode::KeyS
                        | KeyCode::KeyD
                        | KeyCode::KeyE
                        | KeyCode::Space => self.game.key(&format!("{code:?}"), down, now),
                        _ => (),
                    }
                }
            }
            event => {
                if let Some(input) = pointer(&mut self.cursor, event)
                    && self.attached.is_some()
                {
                    self.game.control(input, wall);
                    self.dirty = true;
                }
            }
        }
        if paused && !self.game.hud.paused() {
            self.window.set_title("Grey Box · F2 detaches");
        }
    }

    fn detach(&mut self, wall: u64) -> Result<(), String> {
        if self.attached.take().is_some() {
            self.game.hide(wall);
            self.device.detach_surface(SURFACE)?;
        }
        Ok(())
    }

    fn pump(&mut self) -> Result<(), String> {
        let now = self.start.elapsed().as_nanos() as u64;
        let wall = self.epoch + now;
        let PhysicalSize { width, height } = self.window.inner_size();
        let wanted = (!self.detached
            && self.visible
            && self.window.is_minimized() != Some(true)
            && width >= 280
            && height >= 56)
            .then_some(Size { width, height });
        if self.attached.is_some() && (wanted.is_none() || self.device.surface_lost(SURFACE)) {
            self.detach(wall)?;
        }
        if let Some(area) = wanted
            && Some(area) != self.attached
        {
            if self.attached.is_some() {
                self.device.resize_window(SURFACE, area)?;
                self.game.view(area);
            } else {
                self.device
                    .attach_window(SURFACE, area, self.window.clone())?;
                self.game.attach(area, wall);
            }
            self.attached = Some(area);
            self.dirty = true;
        }
        if Instant::now() >= self.next {
            // Pump platform callbacks here, even while paused or without a surface.
            self.callbacks += 1;
            if self.callbacks.is_multiple_of(60) && self.game.hud.paused() && !self.detached {
                self.window.set_title(&format!(
                    "Grey Box · {} callbacks · F2 detaches",
                    self.callbacks
                ));
            }
            if self.attached.is_some() && (self.dirty || !self.game.hud.paused()) {
                self.game.draw(&mut self.device, now, wall);
                self.dirty = false;
            }
            self.next = self.start + Duration::from_nanos(now + PERIOD);
        }
        Ok(())
    }
}

fn pointer(cursor: &mut (i32, i32), event: WindowEvent) -> Option<Input> {
    match event {
        WindowEvent::CursorMoved { position, .. } => {
            *cursor = (position.x as i32, position.y as i32);
            None
        }
        // Win32 winit omits CursorMoved on reentry at the same pixel.
        // Cancel the old press but retain that pixel for a new one.
        WindowEvent::CursorLeft { .. } => Some(Input::Cancel),
        WindowEvent::MouseInput {
            button: MouseButton::Left,
            state,
            ..
        } => {
            let (x, y) = *cursor;
            Some(if state == ElementState::Pressed {
                Input::Down(x, y)
            } else {
                Input::Up(x, y)
            })
        }
        _ => None,
    }
}

#[test]
fn resume_at_the_same_pixel_after_leaving_the_window() {
    let device_id = winit::event::DeviceId::dummy();
    let click = |state| WindowEvent::MouseInput {
        device_id,
        state,
        button: MouseButton::Left,
    };
    let mut hud = hud::Hud::new(false);
    let mut cursor = (-1, -1);
    let mut send = |event| {
        if let Some(input) = pointer(&mut cursor, event) {
            hud.input(input);
        }
        hud.paused()
    };
    send(WindowEvent::CursorMoved {
        device_id,
        position: (192., 24.).into(),
    });
    send(click(ElementState::Pressed));
    assert!(send(click(ElementState::Released)));
    send(WindowEvent::CursorLeft { device_id });
    send(WindowEvent::CursorEntered { device_id });
    send(click(ElementState::Pressed));
    assert!(!send(click(ElementState::Released)));
}

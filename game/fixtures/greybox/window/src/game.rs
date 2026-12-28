use crate::hud::Hud;
use exact_game_greybox::{Args, hosted_with_bundle_for};
use exact_game_hosted::exact_game_host::{
    Event, Format, Frame, FrameClock, HostTime, Input, ViewFacts, WallTime, World,
};
use exact_game_hosted::{DeviceEvent, HostedWorld, VIEW};
use exact_gpu_device::{
    Capabilities, Command, Device, PresentTarget, ReplyBody, Size, Submissions, SurfaceId,
    TextureUsage,
};

pub const PERIOD: u64 = 16_666_667;
pub const CAPS: Capabilities = Capabilities::BASE_INSTANCE;
pub const SURFACE: SurfaceId = SurfaceId(1);

pub struct Game {
    world: HostedWorld,
    pub hud: Hud,
    submissions: Submissions,
    record: String,
    ready: bool,
}

impl Game {
    pub fn new(generation: u32, register: &mut dyn FnMut(&[u8]) -> Result<(), String>) -> Self {
        let bundle = include_bytes!("../greybox.shaders");
        let mut world = hosted_with_bundle_for(Args::default(), Some(bundle), CAPS, false).unwrap();
        world
            .shaders(Format::Rgba8Unorm, generation, register)
            .unwrap();
        Self {
            world,
            hud: Hud::new(false),
            submissions: Submissions::default(),
            record: String::new(),
            ready: false,
        }
    }

    pub fn hide(&mut self, wall: u64) {
        self.control(exact_windows::Input::Cancel, wall);
        self.state(Event::Hide, wall);
    }

    pub fn attach(&mut self, size: Size, wall: u64) {
        let returning = self.world.view_facts().is_some();
        self.view(size);
        if returning {
            self.state(Event::Show, wall);
        }
    }

    pub fn view(&mut self, size: Size) {
        self.ready = false;
        self.world
            .view(ViewFacts {
                points: [size.width as f32, size.height as f32],
                scale: 1.,
                safe: [0.; 4],
            })
            .unwrap();
    }

    pub fn key(&mut self, code: &str, down: bool, now: u64) {
        if !self.hud.paused() {
            self.world
                .admit(Input::Device {
                    at: HostTime(now),
                    event: DeviceEvent::Key(code.into(), down),
                })
                .unwrap();
        }
    }

    pub fn state(&mut self, event: Event, wall: u64) {
        self.world.state(event, WallTime(wall)).unwrap();
    }

    pub fn control(&mut self, input: exact_windows::Input, wall: u64) {
        let paused = self.hud.paused();
        self.hud.input(input);
        if self.hud.paused() != paused {
            self.state(
                if paused {
                    Event::Restore
                } else {
                    Event::Interrupt
                },
                wall,
            );
        }
    }

    fn frame(&mut self, now: u64, wall: u64) -> Frame {
        // Restart a stopped clock for one redraw. Its first reading takes no ticks.
        let paused = self.hud.paused();
        if paused {
            self.state(Event::Restore, wall);
        }
        let mut frame = Frame {
            commands: vec![],
            bytes: vec![],
        };
        let clock = FrameClock {
            began: HostTime(now),
            target: HostTime(now + PERIOD),
            period: PERIOD,
        };
        let answer = self.world.frame(clock, &mut frame).unwrap();
        if paused {
            self.state(Event::Interrupt, wall);
        }
        let record = self.world.record(&mut self.record).unwrap();
        assert!(record.refused.is_empty(), "{:?}", record.refused);
        if record.sequence.is_some() {
            self.hud.record(&self.record);
        }
        // Allow the window to copy its opaque HUD into the game's color target.
        let PresentTarget::Surface { texture, .. } = self.world.session().target(VIEW).unwrap()
        else {
            unreachable!()
        };
        for command in &mut frame.commands {
            if let Command::CreateTexture(id, desc) = command
                && *id == texture
            {
                desc.usage = desc.usage | TextureUsage::COPY_DST;
            }
        }
        if let Some(picture) = answer.picture {
            self.hud.draw(&mut frame, picture);
        }
        // The window can still need its picture after the world goes to
        // rest. Present the last texture until a resize replaces it.
        self.ready |= answer.picture.is_some();
        if self.ready {
            frame.commands.push(Command::Present {
                target: PresentTarget::Surface {
                    surface: SURFACE,
                    texture,
                },
            });
        }
        frame
    }

    pub fn draw(&mut self, device: &mut impl Device, now: u64, wall: u64) {
        let frame = self.frame(now, wall);
        if !frame.commands.is_empty() {
            self.submissions.submit(device, &frame);
        }
        let replies = device.poll();
        for reply in &replies {
            match reply.body {
                ReplyBody::Refused(_) | ReplyBody::Fault { .. } | ReplyBody::DeviceLost { .. } => {
                    panic!("{reply:?}")
                }
                _ => (),
            }
        }
        self.world.replies(&replies);
    }
}

#[test]
fn a_paused_window_can_be_replaced_and_resumed_from_contract() {
    use exact_game_greybox::Walker;
    use exact_gpu_device::{ResourceTable, validate_native};
    use exact_windows::Input::{Down, Up};

    let mut gpu = ResourceTable::new(1, CAPS);
    gpu.attach(SURFACE);
    let mut now = 0;
    let mut game = Game::new(1, &mut |_| Ok(()));
    game.attach(
        Size {
            width: 640,
            height: 360,
        },
        now,
    );
    let mut step = |game: &mut Game, count: usize, now: &mut u64| {
        for _ in 0..count {
            let f = game.frame(*now, *now);
            if game.ready {
                assert!(
                    matches!(f.commands.last(), Some(Command::Present { .. })),
                    "the host must present the resting world"
                );
            }
            let changes = validate_native(&f, &gpu, |_, _| Ok(())).unwrap();
            gpu.commit(changes);
            *now += PERIOD;
        }
    };
    step(&mut game, 3, &mut now);
    game.key("KeyW", true, now);
    step(&mut game, 90, &mut now);
    game.key("KeyW", false, now);
    game.key("KeyE", true, now);
    step(&mut game, 2, &mut now);
    game.key("KeyE", false, now);
    assert_eq!(game.record, r#"{"beacons":{"beacons":1}}"#);
    let speed = |game: &Game| {
        let mut result = None;
        game.world
            .session()
            .sim()
            .unwrap()
            .world()
            .query::<&Walker>()
            .for_each(|w| result = Some(w.velocity.x));
        result.unwrap()
    };
    game.key("KeyD", true, now);
    step(&mut game, 24, &mut now);
    assert!(speed(&game) > 0., "D must move the player before detach");
    game.control(Down(192, 24), now);
    game.hide(now);
    game.attach(
        Size {
            width: 480,
            height: 360,
        },
        now,
    );
    game.control(Up(192, 24), now);
    assert!(
        !game.hud.paused(),
        "a stale release must not pause the game"
    );
    step(&mut game, 45, &mut now);
    assert_eq!(speed(&game), 0.);
    let tick = |game: &Game| game.world.session().sim().unwrap().tick();
    let before = tick(&game);
    for input in [Down(192, 24), Up(192, 24)] {
        game.control(input, now);
    }
    assert!(game.hud.paused(), "Contract must hold the pause");
    step(&mut game, 1, &mut now);
    game.hide(now);
    now += 60 * PERIOD;
    game.attach(
        Size {
            width: 640,
            height: 360,
        },
        now,
    );
    step(&mut game, 1, &mut now);
    assert_eq!(tick(&game), before);
    assert!(game.hud.paused(), "Contract must hold the pause");
    for input in [Down(192, 24), Up(192, 24)] {
        game.control(input, now);
    }
    step(&mut game, 3, &mut now);
    assert!(tick(&game).0 > before.0, "Resume must advance the clock");
    assert_eq!(game.record, r#"{"beacons":{"beacons":1}}"#);
}

use crate::{producers, Args, Dice, IDENTITY, ROLL, SEED};
use exact_game_core::{Inbound, Player};
#[cfg(any(target_vendor = "apple", test))]
use exact_game_hosted::exact_game_host::{Made, WallTime};
use exact_game_hosted::{exact_game_host::Refusal, HostedWorld};
use exact_game_session::{core::data, Origin, Renderer, Session};

/// The world an app's canvas starts. It takes no arguments.
pub fn hosted_world(_: &str, bundle: Option<&[u8]>) -> Result<HostedWorld, Refusal> {
    hosted_world_for(bundle, exact_gpu_device::Capabilities::default(), false)
}

/// `eager_pipelines` makes every pipeline at once, for the shader bake.
pub fn hosted_world_for(
    bundle: Option<&[u8]>,
    capabilities: exact_gpu_device::Capabilities,
    eager_pipelines: bool,
) -> Result<HostedWorld, Refusal> {
    let mut session = Session::new(0, 0);
    if bundle.is_some() {
        session.record_shader_selections().map_err(Refusal)?;
    }
    let args = data::encode(&Args::default());
    session
        .make_with(
            || Ok(Origin::of::<Dice>(IDENTITY, args, SEED, producers)),
            move |generation, lifetime| {
                let mut renderer = Renderer::new(capabilities, generation, lifetime);
                if eager_pipelines {
                    renderer.materialize_pipelines();
                }
                renderer
            },
        )
        .map_err(|why| Refusal(why.to_string()))?;
    let mut keys = exact_game_input::Bindings::new();
    keys.bind_action(Player(0), ROLL, "Shake")
        .map_err(|why| Refusal(why.to_string()))?;
    session
        .devices(keys)
        .map_err(|why| Refusal(why.to_string()))?;
    let world = HostedWorld::new(session, bundle.map(<[u8]>::to_vec))?;
    Ok(world.with_posts(|_, text| match text {
        ROLL => Ok(Inbound {
            topic: text.into(),
            payload: Vec::new(),
        }),
        _ => Err(Refusal("Unknown dice command. Send roll.".into())),
    }))
}

#[cfg(any(target_vendor = "apple", test))]
pub fn apple_world(
    _: &str,
    kept: Option<&[u8]>,
    at: WallTime,
    sides: exact_apple_world::Sides,
) -> Result<Made<exact_apple_world::AppleDeviceEvent>, Refusal> {
    let hosted = hosted_world_for(sides.shaders, sides.capabilities, false)?;
    exact_apple_world::RenderedWorld::from_hosted(hosted, sides, kept, at)
}

#[test]
fn an_apple_shake_and_the_roll_button_each_wake_a_resting_game_once() {
    use exact_apple_world::{AppleDeviceEvent, Sides, WorldMake};
    use exact_game_hosted::exact_game_host::{
        Format, Frame, FrameClock, HostTime, Input, Next, ViewFacts,
    };
    let make: WorldMake = apple_world;
    let sides = Sides::new(std::sync::Arc::new(|| {}));
    let Made::Ready { mut world, .. } = make("{}", None, WallTime(0), sides).unwrap() else {
        panic!("fresh dice game refused");
    };
    world
        .shaders(Format::Rgba8Unorm, 0, &mut |_| Ok(()))
        .unwrap();
    world
        .view(ViewFacts {
            points: [272.; 2],
            scale: 1.,
            safe: [0.; 4],
        })
        .unwrap();
    let period = 16_666_667;
    let mut previous = [0; 5];
    let mut began = HostTime(0);
    for turn in 0..3 {
        match turn {
            1 => world
                .admit(Input::Device {
                    at: began,
                    event: AppleDeviceEvent::Shake,
                })
                .unwrap(),
            2 => world
                .admit(Input::Post {
                    at: began,
                    text: "roll",
                })
                .unwrap(),
            _ => {}
        }
        assert!((0..10).any(|_| {
            let target = HostTime(began.0 + period);
            let mut out = Frame {
                commands: vec![],
                bytes: vec![],
            };
            let answer = world
                .frame(
                    FrameClock {
                        began,
                        target,
                        period,
                    },
                    &mut out,
                )
                .unwrap();
            began = target;
            answer.next == Next::Rest
        }));
        let now = WallTime(began.0);
        let mut copy = hosted_world("{}", None).unwrap();
        copy.load_on_mount(&world.save(now).unwrap(), now).unwrap();
        let sim = copy.session().sim().unwrap();
        assert_eq!(sim.tick().0, turn + 1);
        let faces = sim.world().resource::<crate::Tray>().dice.map(|d| d.face);
        if turn != 0 {
            assert_ne!(faces, previous);
        }
        previous = faces;
    }
}

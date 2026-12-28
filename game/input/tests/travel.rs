//! Each pulse reads one indexed binding row.
use exact_game_core::{Player, Tick};
use exact_game_input::{Bindings, ConnectionId, Device, Hub, RawEvent};

#[cfg(debug_assertions)]
fn visits(size: usize, scan: bool) -> usize {
    let mut b = Bindings::new();
    let p = Player(0);
    b.bind_axis(p, "look", "PointerMotion", Default::default())
        .unwrap();
    b.bind_action(p, "next", "WheelDown").unwrap();
    b.bind_action(p, "roll", "Shake").unwrap();
    for i in 0..(size - 3) {
        b.bind_action(Player(i as u8 + 1), "act", "KeyF").unwrap();
    }
    let mut hub = Hub::new(b);
    let mouse = ConnectionId(1);
    hub.join(mouse, Device::pointer("mouse"), Some(p), Tick(0))
        .unwrap();
    let phone = ConnectionId(2);
    let sensor = Device::new(exact_game_input::DeviceKind::Motion, "motion");
    hub.join(phone, sensor, Some(p), Tick(0)).unwrap();
    if scan {
        hub.inject_fault(exact_game_input::HubFault::ScanAll);
    }
    let before = hub.binding_visits();
    hub.raw(mouse, RawEvent::Motion([64, 0]), Tick(0));
    hub.raw(mouse, RawEvent::Wheel([0, 1]), Tick(0));
    hub.raw(phone, RawEvent::Shake, Tick(0));
    hub.binding_visits() - before
}
#[cfg(debug_assertions)]
#[test]
fn each_bound_pulse_visits_one_row_at_either_size() {
    for n in [8, 64] {
        assert_eq!(visits(n, false), 3);
    }
}
#[cfg(debug_assertions)]
#[test]
fn a_scan_for_each_pulse_exceeds_three_rows() {
    for (rows, expected) in [(8, 27), (64, 195)] {
        assert_eq!(visits(rows, true), expected);
        assert!(expected > 3);
    }
}

#[test]
fn wheel_steps_leave_an_action_held_by_a_button_alone() {
    let p = Player(0);
    let id = ConnectionId(0);
    let b = Bindings::parse(concat!(
        "p0 action next MouseLeft\n",
        "p0 action next WheelDown\n",
        "p0 axis turn PointerMotion scale=0.125",
    ))
    .unwrap();
    assert_eq!(Bindings::parse(&b.to_text()).unwrap(), b);
    let mut hub = Hub::new(b);
    hub.join(id, Device::pointer("mouse"), Some(p), Tick(0))
        .unwrap();
    let button = |down| RawEvent::PointerButton {
        button: exact_game_input::PointerButton::Left,
        down,
    };
    assert_eq!(hub.raw(id, button(true), Tick(0)).len(), 1);
    assert!(hub.raw(id, RawEvent::Wheel([0, 1]), Tick(0)).is_empty());
    assert_eq!(hub.raw(id, button(false), Tick(0)).len(), 1);
    assert_eq!(hub.raw(id, RawEvent::Wheel([0, 1]), Tick(0)).len(), 2);
}

#[test]
fn shake_binds_an_action_without_requesting_pointer_capture() {
    let p = Player(0);
    let mut b = Bindings::new();
    b.bind_action(p, "roll", "Space").unwrap();
    b.bind_action(p, "roll", "Shake").unwrap();
    assert!(!b.wants_pointer(p) && !b.wants_wheel(p));
    assert_eq!(Bindings::parse(&b.to_text()).unwrap(), b);
    assert!(b.bind_action(p, "jump", "Shake").is_err());
    assert!(b.bind_axis(p, "look", "Shake", Default::default()).is_err());
}

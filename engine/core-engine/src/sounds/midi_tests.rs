use super::*;

fn route(input: &str, output: &str) -> Option<([Value; 4], Value, Value)> {
    Some((
        [
            Value::Unit,
            Value::Number(120.),
            Value::Number(0.),
            Value::Unit,
        ],
        Value::str(input),
        Value::str(output),
    ))
}

fn host() -> Midi {
    let mut m = Midi::default();
    m.prefer(None, Some(&["keys".into()]), Some(&["synth".into()]))
        .unwrap();
    assert!(!m.output("synth"));
    assert!(m.route(route("keys", ""), 0.).is_err());
    m.request();
    m
}

#[test]
fn only_requested_connected_ports_can_carry_a_clock() {
    let mut m = host();
    assert!(m.route(route("keys", "synth"), 0.).is_err());
    assert!(m.route(route("other", ""), 0.).is_err());
    assert!(m.route(route("", "other"), 0.).is_err());
    m.prefer(None, None, Some(&[])).unwrap();
    assert_eq!(m.ports.outputs, [("synth".into(), false)]);
    assert!(!m.output("synth"));
    m.prefer(Some("denied"), None, None).unwrap();
    m.request();
    assert!(m.route(route("keys", ""), 0.).is_err());
    assert!(m.sent.is_empty());
}

#[test]
fn input_clock_estimates_and_resumes_at_a_song_position() {
    let mut m = host();
    assert!(m.route(route("keys", ""), 0.).unwrap().is_none());
    let mut send = |at, data| m.receive("keys", at, &[(at, data)]).unwrap();
    for i in 1..=60 {
        send(25. * f64::from(i), vec![0xf8]);
    }
    send(1500., vec![0xfa]);
    let p = m.position(1500.).unwrap();
    assert_eq!((p.bpm, p.anchor_at, p.anchor_beat), (100., 1525., 0.));
    let f = m.follow.as_ref().unwrap();
    assert_eq!(f.window(), clock::WINDOW);
    assert_eq!(f.position(), 0.);
    assert!(m
        .receive("keys", 1510., &[(1510., vec![0xf8]), (1505., vec![0xf8])])
        .is_err());
    assert_eq!(m.follow.as_ref().unwrap().ticks, 60);
    m.receive(
        "keys",
        1551.,
        &[
            (1524., vec![0xf8]),
            (1551., vec![0xf8]),
            (1551., vec![0xfc]),
        ],
    )
    .unwrap();
    assert!(m.position(1551.).unwrap().clock_stopped);
    m.receive("keys", 1560., &[(1560., vec![0xfb])]).unwrap();
    assert_eq!(m.position(1560.).unwrap().anchor_beat, 2. / 24.);
    m.receive(
        "keys",
        1600.,
        &[
            (1600., vec![0xfc]),
            (1600., vec![0xf2, 4, 1]),
            (1600., vec![0xfb]),
        ],
    )
    .unwrap();
    assert_eq!(m.position(1600.).unwrap().anchor_beat, 33.);
    m.receive("keys", 2200., &[(2200., vec![0xf8])]).unwrap();
    assert_eq!(m.follow.as_ref().unwrap().window(), 1);
}

#[test]
fn output_clock_queues_24_ticks_per_beat_and_retracts_its_tail() {
    let mut m = host();
    m.route(route("", "synth"), 0.).unwrap();
    let segment = Segment {
        at: 0.,
        beat: 0.,
        bpm: 125.,
    };
    m.ticks(segment, 480., 0., false).unwrap();
    assert!(m.sent("synth", &[0xfa], Some(0.)));
    assert_eq!(m.sent.len(), 25);
    for i in 0..24 {
        assert!(m.sent("synth", &[0xf8], Some(f64::from(i) * 20.)));
    }
    m.route(None, 50.).unwrap();
    assert!(m.sent("synth", &[0xf8], Some(100.)));
    assert!(!m.sent("synth", &[0xf8], Some(120.)));
    assert!(m.sent("synth", &[0xfc], Some(100.)));
}

#[test]
fn a_cancelled_retrigger_leaves_the_other_notes_release() {
    let mut m = host();
    let note = Note {
        output: "synth".into(),
        channel: 9,
        key: 36,
        velocity: 100,
        beats: 0.5,
    };
    m.note(&note, 1, 0., 120.).unwrap();
    m.note(&note, 2, 100., 120.).unwrap();
    m.retract(20., false);
    assert!(m.sent("synth", &[0x99, 36, 100], Some(0.)));
    assert!(m.sent("synth", &[0x89, 36, 0], Some(250.)));
    assert_eq!(m.sent.len(), 2);
    m.retract(40., true);
    assert!(m.sent("synth", &[0x89, 36, 0], Some(40.)));
}

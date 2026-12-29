use super::*;

#[test]
fn an_authored_clock_needs_a_literal_grant_and_a_connected_input() {
    let dir = Dir::fresh().unwrap();
    let write = |file: &str, text: &str| std::fs::write(dir.0.join(file), text).unwrap();
    write(
        "app.contract",
        r#"type Step = {
  beat: number, src: string, gain: number, group: string, note: number,
  velocity: number, channel: number, duration: number, haptic: string,
}
type Track = { beats: number, loops: number, offset: number, output: string, steps: Step[] }
type Position = { state: string, reason: string, bpm: number, anchorAt: number }
component App:
  state playing = false
  state tracks: Track[] = []
  resource position = exactTransport() as shape Position
  action start:
    playing = true
  sequence click when playing:
    play(tracks, bpm=120, clock="keys")
  view:
    column:
      text position.state testId="phase"
      button "Start" press=start testId="start"
"#,
    );
    write(
        "app.test.contract",
        r#"test "clock"
  prefer midi.state granted midi.inputs "keys"
  tap "start"
  expect text "phase" == "waiting"
  tap midi "keys" clock 100 500
  expect state position.bpm == 100
  tap midi "keys" fa
  expect state position.anchorAt == 525
  tap midi "keys" fc
  expect state position.reason == "clock"
"#,
    );
    let run = || exact_test(&dir.0, "app.test.contract");
    let refused = run();
    assert!(
        failures(&refused)
            .iter()
            .any(|(_, errors)| errors.iter().any(|e| e.contains("device.midi"))),
        "{refused:?}"
    );
    std::fs::create_dir(dir.0.join("strings")).unwrap();
    write("strings/en.json", r#"{"purpose.midi":"Play with a clock"}"#);
    write(
        "app.ts",
        r#"export const grants = "device.midi purpose.midi";"#,
    );
    let passed = run();
    assert_eq!(passed.text, "1 tests, 0 failed", "{passed:?}");
    write(
        "app.test.contract",
        r#"test "not connected"
  prefer midi.state granted midi.inputs "other"
  tap "start"
"#,
    );
    let missing = run();
    assert!(
        failures(&missing)
            .iter()
            .any(|(_, errors)| !errors.is_empty()),
        "{missing:?}"
    );
}

#[test]
fn a_sequence_publishes_its_anchor_and_retracts_pending_hits() {
    let dir = Dir::fresh().unwrap();
    let assets = dir.0.join("assets");
    std::fs::create_dir(&assets).unwrap();
    std::fs::write(
        assets.join("beat.wav"),
        b"RIFF\x28\0\0\0WAVEfmt \x10\0\0\0\x01\0\x01\0\x40\x1f\0\0\x80\x3e\0\0\x02\0\x10\0data\x04\0\0\0\0\0\0\0",
    ).unwrap();
    std::fs::write(dir.0.join("app.contract"), r#"sound "assets/beat.wav"
type Step = {
  beat: number, src: string, gain: number, group: string, note: number,
  velocity: number, channel: number, duration: number, haptic: string,
}
type Track = { beats: number, loops: number, offset: number, output: string, steps: Step[] }
type Position = { state: string, reason: string, bpm: number, anchorBeat: number }
fn hit(level: number) -> Step = Step(beat=0, src="assets/beat.wav", gain=level, group="", note=76, velocity=127, channel=9, duration=0.1, haptic="impact-light")
component App:
  state playing = false
  state level = 1
  state external = ""
  resource position = exactTransport() as shape Position
  derive tracks = [Track(beats=1, loops=0, offset=0, output="", steps=[hit(level)])]
  action toggle:
    playing = !playing
  action soften:
    level = 0.5
  action follow:
    external = "input"
  sequence click when playing:
    play(tracks, bpm=120, from=-1, countIn=[hit(1)], clock=external)
  view:
    column:
      text position.state testId="phase"
      button "Start" press=toggle testId="toggle"
      button "Soft" press=soften testId="soft"
      button "Follow" press=follow testId="follow"
"#).unwrap();
    std::fs::write(
        dir.0.join("app.test.contract"),
        r#"test "readout"
  expect text "phase" == "stopped"
  tap "toggle"
  expect text "phase" == "countin"
  expect state position.anchorBeat == -1
  clock +2250
  expect text "phase" == "playing"
  expect sound has "assets/beat.wav" at 1500 gain 1 ends 1500.25
  tap "soft"
  expect sound has "assets/beat.wav" at 2500 gain 1 by edit ends 2500
  expect sound has "assets/beat.wav" at 2500 gain 0.5 by end
  tap "toggle"
  expect sound has "assets/beat.wav" at 2500 gain 0.5 by cancelled
  expect sound missing "assets/beat.wav" at 2500 by end
  expect state position.reason == "gate"
test "new session"
  expect sound missing "assets/beat.wav"
  expect state position.bpm == 0
"#,
    )
    .unwrap();
    let outcome = exact_test(&dir.0, "app.test.contract");
    assert_eq!(
        outcome.text,
        "2 tests, 0 failed",
        "{:?}",
        failures(&outcome)
    );
    std::fs::write(
        dir.0.join("app.test.contract"),
        r#"test "bad gain"
  tap "toggle"
  expect sound has "assets/beat.wav" at 0 gain 0.125
test "cannot silently replace external time"
  tap "follow"
  tap "toggle"
"#,
    )
    .unwrap();
    let outcome = exact_test(&dir.0, "app.test.contract");
    let cases = failures(&outcome);
    assert_eq!(cases.len(), 2, "{outcome:?}");
    assert!(
        cases[0].1.iter().any(|f| f.contains("gain 0.125")),
        "{cases:?}"
    );
    assert!(!cases[1].1.is_empty(), "{cases:?}");
}

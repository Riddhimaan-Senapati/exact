use super::*;
use crate::api::TestMidi;
use contract_syntax::MidiStep;

fn send(client: &Client, action: TestMidi) -> Result<bool, String> {
    let Answer::TestMidi(answer) = call(client, Op::TestMidi(action))? else {
        return Err("Expected a MIDI answer".into());
    };
    answer
}

pub(super) fn run(client: &Client, step: &MidiStep) -> Result<(), String> {
    match step {
        MidiStep::Prefer {
            state,
            inputs,
            outputs,
        } => {
            send(
                client,
                TestMidi::Prefer {
                    state: state.clone(),
                    inputs: inputs.clone(),
                    outputs: outputs.clone(),
                },
            )?;
        }
        MidiStep::Tap { input, data } => {
            send(
                client,
                TestMidi::Receive {
                    input: input.clone(),
                    packets: vec![(0., data.clone())],
                },
            )?;
        }
        MidiStep::Expect {
            output,
            data,
            at,
            present,
        } => {
            let found = send(
                client,
                TestMidi::Sent {
                    output: output.clone(),
                    data: data.clone(),
                    at: *at,
                },
            )?;
            if found != *present {
                return Err(format!("MIDI {output:?} {data:02x?} at {at:?}: expected present={present}, found {found}"));
            }
            return Ok(());
        }
        MidiStep::TapClock { input, bpm, ms } => {
            let period = 60000. / (24. * bpm);
            if !period.is_finite()
                || period < 1.
                || !(0. ..=600000.).contains(ms)
                || ms / period > 65536.
            {
                return Err("Invalid MIDI clock interval".into());
            }
            let mut tick = 1;
            let mut elapsed = 0.;
            while elapsed < *ms {
                let edge = ms.min(elapsed + 50.);
                advance(client, TestClock::Advance(edge - elapsed))?;
                let mut packets = Vec::new();
                while f64::from(tick) * period <= edge {
                    packets.push((f64::from(tick) * period - edge, vec![0xf8]));
                    tick += 1;
                }
                send(
                    client,
                    TestMidi::Receive {
                        input: input.clone(),
                        packets,
                    },
                )?;
                settle(client)?;
                elapsed = edge;
            }
            return Ok(());
        }
    }
    settle(client)
}

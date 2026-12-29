use super::*;
use crate::sounds::midi::Midi;
use crate::sounds::{Op, Voices};
use exact_core_plan::host_facts::{alarm_operation, Transport};

#[derive(Clone, Default)]
pub(super) struct Recorder {
    ports: Option<Box<exact_core_plan::host_facts::MidiPorts>>,
    pub(super) voices: Voices,
    position: Transport,
    history: Vec<Hit>,
}

impl Recorder {
    pub(super) fn open(app: &Compiled, test: bool) -> Box<Self> {
        Box::new(Self::new(test && app.map.declares_device("midi")))
    }

    pub(super) fn new(midi: bool) -> Self {
        let mut r = Self::default();
        r.voices.midi = midi.then(Box::default);
        r
    }
}

#[derive(Clone)]
pub struct Hit {
    id: u64,
    pub src: String,
    pub at: f64,
    pub gain: f64,
    pub ends: f64,
    pub rate: f64,
    pub pan: f64,
    pub by: &'static str,
    pub impact: Option<&'static str>,
}

impl<const DATA: bool, const EDITS: bool, const ROUTES: bool, const SELECT: u32>
    CoreEngine<DATA, EDITS, ROUTES, SELECT>
{
    pub fn sequence_hits(&self) -> Option<&[Hit]> {
        Some(&self.inspect.dev.as_ref()?.transport.as_ref()?.history)
    }

    fn virtual_midi(&mut self) -> Result<&mut Midi, String> {
        self.inspect
            .dev
            .as_mut()
            .and_then(|dev| dev.transport.as_mut())
            .and_then(|r| r.voices.midi.as_deref_mut())
            .ok_or_else(|| "MIDI requires an authored sequence with device.midi".into())
    }

    pub fn prefer_midi(
        &mut self,
        state: Option<&str>,
        inputs: Option<&[String]>,
        outputs: Option<&[String]>,
    ) -> Result<(), String> {
        self.virtual_midi()?.prefer(state, inputs, outputs)?;
        self.publish_midi()
    }

    pub fn deliver_midi(&mut self, input: &str, offsets: &[(f64, Vec<u8>)]) -> Result<(), String> {
        let now = self.session.as_ref().ok_or("No open session")?.now();
        if offsets.len() > 64 || offsets.iter().any(|(dt, _)| !(-50. ..=0.).contains(dt)) {
            return Err("Invalid MIDI batch".into());
        }
        let packets: Vec<_> = offsets
            .iter()
            .map(|(dt, data)| (now + dt, data.clone()))
            .collect();
        self.virtual_midi()?.receive(input, now, &packets)?;
        self.publish_midi()
    }

    fn publish_midi(&mut self) -> Result<(), String> {
        match self.record_sequence(Verdict::Accepted) {
            Verdict::Accepted => Ok(()),
            other => Err(format!("MIDI refused: {other:?}")),
        }
    }

    pub fn sent_midi(&self, output: &str, data: &[u8], at: Option<f64>) -> Result<bool, String> {
        let m = self
            .inspect
            .dev
            .as_ref()
            .and_then(|dev| dev.transport.as_ref())
            .and_then(|r| r.voices.midi.as_ref())
            .ok_or("No authored MIDI host")?;
        Ok(m.sent(output, data, at))
    }

    pub(crate) fn record_sequence(&mut self, verdict: Verdict) -> Verdict {
        if verdict != Verdict::Accepted || self.session.is_none() {
            return verdict;
        }
        let Some(dev) = self.inspect.dev.as_mut() else {
            return verdict;
        };
        let Some(mut recorder) = dev.transport.take() else {
            return verdict;
        };
        let authored = dev.authored;
        let result = self.capture_sequence(&mut recorder, authored);
        self.inspect.dev.as_mut().unwrap().transport = Some(recorder);
        result
    }

    fn capture_sequence(&mut self, recorder: &mut Recorder, authored: bool) -> Verdict {
        let session = self.session.as_mut().unwrap();
        if let Some(m) = recorder.voices.midi.as_mut() {
            if !session.drain_named_commands("requestMIDIAccess").is_empty() {
                m.request()
            }
        }
        if session.commands().iter().any(|(name, _)| {
            matches!(name.as_str(), "share" | "requestMIDIAccess" | "sendMIDI")
                || self
                    .plan
                    .module_named(name)
                    .is_some_and(|m| m.send && alarm_operation(&self.plan, m))
        }) {
            return Verdict::AppRefused;
        }
        let now = session.now();
        recorder.voices.impacts.get_or_insert_default().clear();
        let ops = self.take_sounds(&mut recorder.voices);
        let position = recorder.voices.position(now).unwrap_or_else(|| Transport {
            playing: false,
            counting: false,
            external: false,
            waiting: false,
            clock_stopped: false,
            ..recorder.position.clone()
        });
        for op in ops {
            match op {
                Op::Dropped(_) | Op::Set { .. } => return Verdict::AppRefused,
                Op::Play {
                    id,
                    src,
                    at,
                    gain,
                    rate,
                    pan,
                    ..
                } if authored => {
                    if recorder.history.len() >= 65536 {
                        return Verdict::AppRefused;
                    }
                    let file = self
                        .plan
                        .sounds
                        .iter()
                        .find(|r| self.plan.str(r.src) == src)
                        .unwrap();
                    let ends = at + 1000. * file.frames as f64 / file.rate as f64 / rate;
                    recorder.history.push(Hit {
                        impact: recorder
                            .voices
                            .impacts
                            .as_ref()
                            .and_then(|v| v.iter().find(|h| h.0 == id))
                            .map(|h| h.1),
                        id,
                        src,
                        at,
                        gain,
                        rate,
                        pan,
                        ends,
                        by: "end",
                    });
                }
                Op::End { id, at } if authored => {
                    if let Some(hit) = recorder.history.iter_mut().rev().find(|h| h.id == id) {
                        hit.by = if position.playing {
                            "edit"
                        } else if hit.at >= at {
                            "cancelled"
                        } else {
                            "stop"
                        };
                        hit.ends = at.max(hit.at);
                    }
                }
                _ => {}
            }
        }
        let ports = recorder
            .voices
            .midi
            .as_ref()
            .map(|m| Box::new(m.ports.clone()));
        if position == recorder.position && ports == recorder.ports {
            return Verdict::Accepted;
        }
        recorder.position = position.clone();
        recorder.ports = ports.clone();
        self.update_host_facts(|facts| {
            facts.transport = position;
            facts.midi = ports
        })
    }
}

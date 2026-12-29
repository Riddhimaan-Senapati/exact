use super::*;
use crate::sounds::{Op, Voices};
use exact_core_plan::host_facts::{alarm_operation, Transport};

#[derive(Clone, Default)]
pub(super) struct Recorder {
    pub(super) voices: Voices,
    position: Transport,
    history: Vec<Hit>,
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
        let session = self.session.as_ref().unwrap();
        if session.commands().iter().any(|(name, _)| {
            matches!(name.as_str(), "share" | "requestMIDIAccess")
                || self
                    .plan
                    .module_named(name)
                    .is_some_and(|m| m.send && alarm_operation(&self.plan, m))
        }) {
            return Verdict::AppRefused;
        }
        let now = session.now();
        recorder.voices.impacts.get_or_insert_default().clear();
        recorder.voices.reasons.get_or_insert_default().clear();
        let ops = self.take_sounds(&mut recorder.voices);
        let position = recorder.voices.position(now).unwrap_or_else(|| Transport {
            playing: false,
            counting: false,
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
                    looped,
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
                    let ends = if looped {
                        f64::INFINITY
                    } else {
                        at + 1000. * file.frames as f64 / file.rate as f64 / rate
                    };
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
                    let hit = recorder.history.iter_mut().rev().find(|h| h.id == id);
                    // A group cut can be scheduled after the clip has run out.
                    if let Some(hit) = hit.filter(|h| at < h.ends) {
                        let reasons = recorder.voices.reasons.iter().flatten();
                        let reason = reasons.rev().find(|r| (r.0, r.1) == (id, at));
                        hit.by = if let Some(&(.., by)) = reason {
                            by
                        } else if at > now {
                            // Only a later voice of its group ends one ahead of time.
                            "group"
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
        if position == recorder.position {
            return Verdict::Accepted;
        }
        recorder.position = position.clone();
        self.update_host_facts(|facts| facts.transport = position)
    }
}

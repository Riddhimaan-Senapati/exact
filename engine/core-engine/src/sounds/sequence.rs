use super::segment::{Segment, LOOKAHEAD, REFILL};
use super::*;

#[derive(Clone)]
pub(super) struct Transport {
    pattern: Pattern,
    anchor: Segment,
    until: f64,
}

#[derive(Clone, PartialEq)]
struct Pattern {
    bpm: f64,
    start: f64,
    intro: Vec<Step>,
    tracks: Vec<(f64, Vec<Step>)>,
}

#[derive(Clone, PartialEq)]
struct Step {
    impact: Option<&'static str>,
    beat: f64,
    src: String,
    gain: f64,
}

type Failure = &'static str;

fn number(v: &Value) -> Result<f64, Failure> {
    v.as_number()
        .filter(|x| x.is_finite())
        .ok_or("Invalid sequence number")
}

fn list(v: &Value) -> Result<&[Value], Failure> {
    let Value::List(items) = v else {
        return Err("Invalid sequence list");
    };
    Ok(items.as_slice())
}

fn fields(v: &Value) -> Result<&[Value], Failure> {
    let Value::Record(items) = v else {
        return Err("Invalid sequence record");
    };
    Ok(items.as_slice())
}

impl Pattern {
    fn read(
        [tracks, bpm, start, intro]: &[Value; 4],
        record_impacts: bool,
    ) -> Result<Self, Failure> {
        let bpm = number(bpm)?;
        let start = number(start)?;
        if !(30. ..=300.).contains(&bpm) || !(-4. ..=0.).contains(&start) {
            return Err("Unsupported sequence tempo or count-in");
        }
        let read = |span: f64, steps: &Value| -> Result<Vec<Step>, Failure> {
            let steps = list(steps)?;
            if steps.len() > 128 {
                return Err("Too many sequence steps");
            }
            let mut result = Vec::with_capacity(steps.len());
            for step in steps {
                let row = fields(step)?;
                let [beat, src, gain, group, _, _, _, _, haptic] = row else {
                    return Err("Unsupported sequence step");
                };
                let beat = number(beat)?;
                let impact = match haptic.as_str() {
                    Some("") => None,
                    Some("impact-light") if record_impacts => Some("impact-light"),
                    Some("impact-medium") if record_impacts => Some("impact-medium"),
                    Some("impact-heavy") if record_impacts => Some("impact-heavy"),
                    _ => return Err("Unsupported sequence haptic"),
                };
                if beat < 0. || beat >= span || group.as_str() != Some("") {
                    return Err("Unsupported sequence step");
                }
                result.push(Step {
                    impact,
                    beat,
                    src: src.as_str().ok_or("Invalid sequence sound")?.to_owned(),
                    gain: number(gain)?,
                });
            }
            Ok(result)
        };
        let intro = if start < 0. {
            read(-start, intro)?
        } else {
            Vec::new()
        };
        let tracks = list(tracks)?;
        if tracks.len() > 32 {
            return Err("Too many sequence tracks");
        }
        let mut pattern = Self {
            bpm,
            start,
            intro,
            tracks: Vec::with_capacity(tracks.len()),
        };
        for track in tracks {
            let [beats, loops, offset, output, steps] = fields(track)? else {
                return Err("Invalid sequence track");
            };
            let length = number(beats)?;
            if length < 0.25
                || number(loops)? != 0.
                || number(offset)? != 0.
                || output.as_str() != Some("")
            {
                return Err("Unsupported sequence track");
            }
            pattern.tracks.push((length, read(length, steps)?));
        }
        Ok(pattern)
    }
}

impl Transport {
    fn hits<'a>(
        &'a self,
        now: f64,
        end: f64,
        edited: bool,
    ) -> Result<Vec<(f64, &'a Step)>, Failure> {
        let mut hits = Vec::new();
        let from = self.until.max(now);
        let mut add = |base: f64, steps: &'a [Step]| -> Result<(), Failure> {
            for step in steps {
                let at = self.anchor.time(base + step.beat);
                if from <= at && at < end && !(edited && at == now) {
                    if hits.len() == 256 {
                        return Err("Too many sequence hits");
                    }
                    hits.push((at, step));
                }
            }
            Ok(())
        };
        add(self.pattern.start, &self.pattern.intro)?;
        for (length, steps) in &self.pattern.tracks {
            let first = (self.anchor.beat_at(from) / length).floor() as i64;
            let last = (self.anchor.beat_at(end) / length).ceil() as i64;
            for k in first.saturating_sub(1).max(0)..=last.saturating_add(1) {
                add(k as f64 * length, steps)?;
            }
        }
        hits.sort_by(|a, b| a.0.total_cmp(&b.0));
        Ok(hits)
    }
}

impl Voices {
    #[cfg(exact_engine_development)]
    pub(crate) fn position(&self, now: f64) -> Option<exact_core_plan::host_facts::Transport> {
        let anchor = self.transport.as_ref()?.anchor;
        Some(exact_core_plan::host_facts::Transport {
            playing: true,
            counting: anchor.beat_at(now) < 0.,
            bpm: anchor.bpm,
            anchor_at: anchor.at,
            anchor_beat: anchor.beat,
        })
    }
    pub fn set_sequence_hidden(&mut self, hidden: bool) {
        self.hidden = hidden;
        self.stopped |= hidden && self.transport.is_some();
    }

    pub fn next_sequence_wake(&self) -> Option<f64> {
        self.transport.as_ref().map(|t| t.until - REFILL)
    }

    fn retract(&mut self, now: f64, stop: bool, ops: &mut Vec<Op>) {
        self.voices.retain(|voice| {
            if !voice.sequenced || (!stop && voice.start <= now) {
                return true;
            }
            if voice.start > now || voice.active(now) {
                ops.push(Op::End {
                    id: voice.id,
                    at: now,
                });
            }
            false
        });
    }

    pub(super) fn sequence(
        &mut self,
        plan: &Plan,
        now: f64,
        inputs: Result<Option<[Value; 4]>, Failure>,
        ops: &mut Vec<Op>,
    ) {
        let result = inputs.and_then(|v| {
            if v.is_none() {
                self.stopped = false;
            } else if self.hidden {
                self.stopped = true;
            }
            match v.filter(|_| !self.stopped) {
                Some(args) => self.fill(plan, now, args, ops),
                None => {
                    self.transport = None;
                    self.retract(now, true, ops);
                    Ok(())
                }
            }
        });
        if let Err(reason) = result {
            self.transport = None;
            self.retract(now, true, ops);
            ops.push(Op::Dropped(reason));
        }
    }

    fn fill(
        &mut self,
        plan: &Plan,
        now: f64,
        inputs: [Value; 4],
        ops: &mut Vec<Op>,
    ) -> Result<(), Failure> {
        #[cfg(exact_engine_development)]
        let impacts = self.impacts.is_some();
        #[cfg(not(exact_engine_development))]
        let impacts = false;
        let pattern = Pattern::read(&inputs, impacts)?;
        let mut edited = false;
        let mut transport = match self.transport.take() {
            Some(t) if t.pattern == pattern => t,
            prev => {
                edited = prev.is_some();
                let beat = prev.map_or(pattern.start, |t| t.anchor.beat_at(now));
                Box::new(Transport {
                    anchor: Segment {
                        at: now,
                        beat,
                        bpm: pattern.bpm,
                    },
                    pattern,
                    until: now,
                })
            }
        };
        if now >= transport.until - REFILL {
            let end = now + LOOKAHEAD;
            let hits = transport.hits(now, end, edited)?;
            if edited {
                self.retract(now, false, ops);
            }
            for (at, step) in hits {
                let args = [
                    Value::str(&step.src),
                    Value::Number(at),
                    Value::Number(step.gain),
                ];
                let prior = self.next;
                self.apply(plan, now, None, "playSound", &args, ops);
                if self.next != prior {
                    let voice = self.voices.last_mut().unwrap();
                    voice.sequenced = true;
                    #[cfg(exact_engine_development)]
                    if let (Some(impacts), Some(impact)) = (&mut self.impacts, step.impact) {
                        impacts.push((voice.id, impact));
                    }
                }
            }
            transport.until = end;
        }
        self.transport = Some(transport);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Value::Number as N;

    fn step(beat: f64, src: &str, gain: f64) -> Value {
        Value::record(vec![
            N(beat),
            Value::str(src),
            N(gain),
            Value::str(""),
            N(-1.),
            N(0.),
            N(9.),
            N(0.1),
            Value::str(""),
        ])
    }

    fn track(beats: f64, steps: Vec<Value>) -> Value {
        Value::record(vec![
            N(beats),
            N(0.),
            N(0.),
            Value::str(""),
            Value::list(steps),
        ])
    }

    #[test]
    fn independent_loops_and_clock_windows() {
        let mut builder = exact_plan::builder::PlanBuilder::new(0, 0);
        for name in ["kick", "hat", "clap"] {
            builder.sound(name, 480, 48000, 1, "");
        }
        let args = [
            Value::list(vec![
                track(4., vec![step(0., "kick", 1.), step(2.5, "kick", 0.8)]),
                track(1., vec![step(0.5, "hat", 0.35)]),
                track(3., vec![step(2., "clap", 0.7)]),
            ]),
            N(120.),
            N(0.),
            Value::list(vec![]),
        ];
        let mut voices = Voices::default();
        let mut ops = Vec::new();
        for now in [0., 250., 500., 1000., 1500., 2000.] {
            voices.sequence(builder.plan(), now, Ok(Some(args.clone())), &mut ops);
        }
        let hits: Vec<_> = ops
            .iter()
            .map(|op| match op {
                Op::Play { src, at, gain, .. } => (src.as_str(), *at, *gain),
                other => panic!("{other:?}"),
            })
            .collect();
        assert_eq!(
            hits,
            [
                ("kick", 0., 1.),
                ("hat", 250., 0.35),
                ("hat", 750., 0.35),
                ("clap", 1000., 0.7),
                ("kick", 1250., 0.8),
                ("hat", 1250., 0.35),
                ("hat", 1750., 0.35),
                ("kick", 2000., 1.),
                ("hat", 2250., 0.35),
                ("clap", 2500., 0.7),
                ("hat", 2750., 0.35)
            ]
        );
        assert_eq!(voices.next_sequence_wake(), Some(2500.));
        let mut end = Vec::new();
        voices.sequence(builder.plan(), 2250., Ok(None), &mut end);
        assert_eq!(voices.next_sequence_wake(), None);
        assert_eq!(
            end,
            [
                Op::End { id: 9, at: 2250. },
                Op::End { id: 10, at: 2250. },
                Op::End { id: 11, at: 2250. }
            ]
        );
    }
}

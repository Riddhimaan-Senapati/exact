use super::clock::{self, Follow, Heard, HOLD};
use super::segment::Segment;
use exact_core_plan::host_facts::{MidiPorts, Transport};
use exact_plan::Value;

#[cfg(test)]
#[path = "midi_tests.rs"]
mod tests;

type Failure = &'static str;

#[derive(Clone, PartialEq)]
pub(super) struct Note {
    pub output: String,
    pub key: u8,
    pub velocity: u8,
    pub channel: u8,
    pub beats: f64,
}

#[derive(Clone)]
struct Message {
    at: f64,
    port: String,
    bytes: Vec<u8>,
    voice: Option<u64>,
}

#[derive(Clone)]
struct Sender {
    port: String,
    tick: i64,
    started: bool,
}

#[derive(Clone)]
pub(crate) struct Midi {
    pub(crate) ports: MidiPorts,
    requested: &'static str,
    sent: Vec<Message>,
    sender: Option<Sender>,
    clock_floor: f64,
    pub(super) follow: Option<Follow>,
    pub(super) restart: bool,
    pub(super) horizon: f64,
    stopped: bool,
}

impl Default for Midi {
    fn default() -> Self {
        Self {
            ports: MidiPorts {
                access: "prompt",
                inputs: Vec::new(),
                outputs: Vec::new(),
            },
            requested: "granted",
            sent: Vec::new(),
            sender: None,
            clock_floor: 0.,
            follow: None,
            restart: false,
            horizon: 0.,
            stopped: false,
        }
    }
}

impl Midi {
    pub(crate) fn prefer(
        &mut self,
        state: Option<&str>,
        inputs: Option<&[String]>,
        outputs: Option<&[String]>,
    ) -> Result<(), Failure> {
        let access = match state {
            Some("prompt") => Some("prompt"),
            Some("granted") => Some("granted"),
            Some("denied") => Some("denied"),
            Some("unavailable") => Some("unavailable"),
            Some(_) => return Err("Invalid MIDI access"),
            None => None,
        };
        for list in [inputs, outputs].into_iter().flatten() {
            if list.len() > 128
                || list.iter().enumerate().any(|(i, name)| {
                    name.is_empty() || name.len() > 256 || list[..i].contains(name)
                })
            {
                return Err("Invalid MIDI ports");
            }
        }
        if let Some(access) = access {
            self.requested = access;
            self.ports.access = access;
        }
        for (list, ports) in [
            (inputs, &mut self.ports.inputs),
            (outputs, &mut self.ports.outputs),
        ] {
            if let Some(names) = list {
                let mut next: Vec<_> = names.iter().map(|name| (name.clone(), true)).collect();
                for (name, _) in ports.iter().filter(|(name, _)| !names.contains(name)) {
                    if next.len() == 128 {
                        break;
                    }
                    next.push((name.clone(), false));
                }
                *ports = next;
            }
        }
        Ok(())
    }

    pub(crate) fn request(&mut self) {
        self.ports.access = self.requested;
    }

    pub(super) fn output(&self, port: &str) -> bool {
        self.ports.access == "granted"
            && self
                .ports
                .outputs
                .iter()
                .any(|(name, connected)| name == port && *connected)
    }

    fn input(&self, port: &str) -> bool {
        self.ports.access == "granted"
            && self
                .ports
                .inputs
                .iter()
                .any(|(name, connected)| name == port && *connected)
    }

    pub(crate) fn sent(&self, port: &str, bytes: &[u8], at: Option<f64>) -> bool {
        self.sent.iter().any(|m| {
            m.port == port && m.bytes == bytes && at.is_none_or(|at| (at - m.at).abs() < 1e-6)
        })
    }

    fn push(
        &mut self,
        port: &str,
        bytes: Vec<u8>,
        at: f64,
        voice: Option<u64>,
    ) -> Result<(), Failure> {
        if self.sent.len() >= 65536 || !at.is_finite() {
            return Err("MIDI record limit");
        }
        self.sent.push(Message {
            at,
            bytes,
            port: port.into(),
            voice,
        });
        Ok(())
    }

    pub(super) fn note(&mut self, note: &Note, id: u64, at: f64, bpm: f64) -> Result<(), Failure> {
        let off = at + note.beats * 60000. / bpm;
        self.push(
            &note.output,
            vec![0x90 | note.channel, note.key, note.velocity],
            at,
            Some(id),
        )?;
        self.push(
            &note.output,
            vec![0x80 | note.channel, note.key, 0],
            off,
            Some(id),
        )
    }

    pub(super) fn retract(&mut self, now: f64, stop: bool) {
        let mut on = None;
        self.sent.retain_mut(|m| {
            let Some(id) = m.voice else { return true };
            if m.bytes[0] & 0xf0 == 0x90 {
                on = Some((id, m.at));
                return m.at <= now + HOLD;
            }
            let Some((_, at)) = on.filter(|(voice, _)| *voice == id) else {
                return false;
            };
            if stop && m.at > now + HOLD {
                m.at = now.max(at)
            }
            at <= now + HOLD
        });
    }

    pub(super) fn ticks(
        &mut self,
        segment: Segment,
        end: f64,
        now: f64,
        edit: bool,
    ) -> Result<(), Failure> {
        let Some(mut out) = self.sender.take() else {
            return Ok(());
        };
        if edit {
            self.sent
                .retain(|m| m.voice.is_some() || m.at <= now + HOLD);
            out.tick = (segment.beat_at(now + HOLD) * 24.).floor() as i64 + 1;
        }
        for _ in 0..=1024 {
            let at = segment.time(out.tick as f64 / 24.);
            if at >= end {
                self.sender = Some(out);
                return Ok(());
            }
            if at >= now.max(self.clock_floor) {
                if !out.started && out.tick >= 0 {
                    self.push(&out.port, vec![0xfa], at, None)?;
                    out.started = true;
                }
                self.push(&out.port, vec![0xf8], at, None)?;
            }
            out.tick = out.tick.checked_add(1).ok_or("MIDI tick overflow")?;
        }
        Err("Too many MIDI clock ticks")
    }

    pub(super) fn route(
        &mut self,
        input: Option<([Value; 4], Value, Value)>,
        now: f64,
    ) -> Result<Option<[Value; 4]>, Failure> {
        let (incoming, outgoing) = match &input {
            Some((_, i, o)) => (
                i.as_str().ok_or("Invalid clock input")?,
                o.as_str().ok_or("Invalid clock output")?,
            ),
            None => ("", ""),
        };
        if (!incoming.is_empty() && (!self.input(incoming) || !outgoing.is_empty()))
            || (!outgoing.is_empty() && !self.output(outgoing))
        {
            return Err("MIDI clock port unavailable");
        }
        if self.sender.as_ref().is_some_and(|s| s.port != outgoing) {
            let old = self.sender.take().unwrap();
            self.sent
                .retain(|m| m.voice.is_some() || m.at <= now + HOLD);
            if old.started {
                self.clock_floor = self
                    .sent
                    .iter()
                    .filter(|m| m.port == old.port && m.bytes == [0xf8])
                    .map(|m| m.at)
                    .fold(now, f64::max);
                self.push(&old.port, vec![0xfc], self.clock_floor, None)?;
            }
        }
        if self.follow.as_ref().is_some_and(|f| f.input != incoming) {
            self.follow = None;
            self.stopped = false;
        }
        let Some((args, _, _)) = input.as_ref() else {
            return Ok(None);
        };
        let start = args[2].as_number().ok_or("Invalid first beat")?;
        let prior = args[1].as_number().ok_or("Invalid tempo")?;
        if !outgoing.is_empty() && self.sender.is_none() {
            self.sender = Some(Sender {
                port: outgoing.into(),
                tick: (start * 24.).ceil() as i64,
                started: false,
            });
        }
        if !incoming.is_empty() {
            let follow = self
                .follow
                .get_or_insert_with(|| Follow::new(incoming, prior, start));
            follow.prior = prior;
            follow.from = start;
            if !follow.running {
                return Ok(None);
            }
        }
        Ok(input.map(|(args, _, _)| args))
    }

    pub(crate) fn receive(
        &mut self,
        input: &str,
        now: f64,
        packets: &[(f64, Vec<u8>)],
    ) -> Result<(), Failure> {
        if !self.input(input) {
            return Err("MIDI input unavailable");
        }
        let follow = self
            .follow
            .as_mut()
            .filter(|f| f.input == input)
            .ok_or("No sequence follows this MIDI input")?;
        if packets.len() > 64 {
            return Err("MIDI packet limit");
        }
        let mut prev = follow.last_tick().unwrap_or(0.);
        for (at, bytes) in packets {
            if !at.is_finite()
                || *at < prev
                || *at > now
                || !matches!(
                    bytes.as_slice(),
                    [0xf8 | 0xfa..=0xfc] | [0xf2, 0..=127, 0..=127]
                )
            {
                return Err("Invalid MIDI clock delivery");
            }
            prev = *at;
        }
        for received in follow.feed(packets, input, &mut Vec::new()) {
            match received {
                Heard::Start { .. } => {
                    self.restart = true;
                    self.stopped = false;
                }
                Heard::Stop => self.stopped = true,
                Heard::Anchor(_) => {}
            }
        }
        if !packets.is_empty() {
            self.horizon = now + clock::LOOKAHEAD;
        }
        Ok(())
    }

    pub(super) fn position(&self, now: f64) -> Option<Transport> {
        let f = self.follow.as_ref()?;
        let anchor = f.seen.unwrap_or(Segment {
            at: 0.,
            beat: 0.,
            bpm: f.tempo(),
        });
        Some(Transport {
            external: true,
            waiting: !f.running,
            clock_stopped: self.stopped,
            background: false,
            playing: f.running,
            counting: f.running && anchor.beat_at(now) < 0.,
            bpm: (f.tempo() * 10.).round() / 10.,
            anchor_at: anchor.at,
            anchor_beat: anchor.beat,
        })
    }
}

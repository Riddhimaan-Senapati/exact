use exact_gpu_device::{ByteRange, Command, Frame, Handle, Rect, Texture};
use exact_windows::{Display, Input, Program};

pub struct Hud(Display);

impl Hud {
    pub fn new(lit: bool) -> Self {
        let bytes = include_bytes!("../hud.plan");
        let program = Program::decode(bytes, if lit { "/lit" } else { "/" }).unwrap();
        let mut view = Display::open(&program, (280, 56), 96, || {}).unwrap();
        view.dispatch(Input::Expose, |f, _| Ok(f)).unwrap();
        Self(view)
    }

    pub fn paused(&self) -> bool {
        self.0.host.title() == Some("Paused")
    }

    pub fn input(&mut self, input: Input) {
        self.0.dispatch(input, |f, _| Ok(f)).unwrap();
    }

    pub fn record(&mut self, json: &str) {
        let fields: serde_json::Value = serde_json::from_str(json).unwrap();
        let lit = match fields["beacons"]["beacons"].as_u64() {
            None => return,
            Some(0) => false,
            Some(1) => true,
            _ => panic!("Grey Box has just one beacon"),
        };
        if lit != (self.0.host.url() == "/lit") {
            *self = Self::new(lit);
        }
    }

    pub fn draw(&self, frame: &mut Frame, picture: Handle<Texture>) {
        let bar = &self.0.host.presented().unwrap().frame;
        let offset = frame.bytes.len() as u32;
        for pixel in &bar.pixels {
            let [a, r, g, b] = pixel.to_be_bytes();
            frame.bytes.extend([r, g, b, a]);
        }
        let (width, height) = (bar.width, bar.height);
        let rect = Rect {
            x: 0,
            y: 0,
            width,
            height,
        };
        let bytes = ByteRange {
            offset,
            length: width * height * 4,
        };
        frame
            .commands
            .push(Command::WriteTexture(picture, rect, bytes, width * 4, 0));
    }
}

#[test]
fn score_and_pause() {
    let mut hud = Hud::new(false);
    assert_eq!(hud.0.host.text("score").unwrap(), "0 beacons lit");
    hud.record(r#"{"beacons":{"beacons":1}}"#);
    assert_eq!(hud.0.host.text("score").unwrap(), "1 beacon lit");
    let button = hud.0.host.presented().unwrap().controls[0].rect;
    assert!(!hud.paused(), "the game starts playing");
    for paused in [true, false] {
        hud.input(Input::Down(button.x + 8, button.y + 8));
        hud.input(Input::Up(button.x + 8, button.y + 8));
        assert_eq!(hud.paused(), paused);
    }
}

//! A `dl` with one title and one value, laid out and read as a grouped list's value cell.
use super::*;
use exact_core_plan::StyleColumn;
use exact_engine_api::Event;
use exact_scene::Authored;

const LONG: &str = "a small animal with fur, four legs and a tail that lives with people";

const APP: &str = r#"component App:
  state preview = "Cat"
  action save:
    preview = "Dog"
  action extend:
    preview = "a small animal with fur, four legs and a tail that lives with people"
  view:
    column:
      button "Save" press=save testId="save"
      button "Extend" press=extend testId="extend"
      list listStyle="inset-grouped":
        section:
          dl testId="plain":
            dt testId="plain-dt":
              text "Meaning" testId="plain-title"
            dd testId="plain-dd":
              text preview line-clamp=1 testId="plain-value"
          link href="/meaning" testId="linked":
            dl:
              dt testId="linked-dt":
                text "Meaning" testId="linked-title"
              dd testId="linked-dd":
                text preview line-clamp=1 testId="linked-value"
          row testId="led":
            image "symbol:settings" alt=""
            dl testId="led-pair":
              dt testId="led-dt":
                text "Meaning" testId="led-title"
              dd testId="led-dd":
                text preview line-clamp=1 testId="led-value"
          row:
            text "Meaning" testId="texts-title"
            text preview line-clamp=1 testId="texts-value"
          for name in ["One", "Two"] key=name:
            dl testId=name:
              dt:
                text name
              dd:
                text preview
"#;

struct App(CoreEngine, Snapshot);

impl App {
    fn open(plan: &Plan, column: StyleColumn, width: f32, font: f32) -> Self {
        let mut sample = sample_at(width, 844.);
        sample.font = font;
        let mut inputs = host(sample.viewport());
        inputs.column = column;
        let engine = if column == StyleColumn::Ios {
            grouped::uikit(plan, inputs)
        } else {
            CoreEngine::new(plan, 1, inputs).unwrap()
        };
        let mut app = Self(engine, Snapshot::default());
        app.0.open("/").unwrap();
        sync_snapshot(&mut app.0, &mut app.1);
        app
    }

    fn press(&mut self, id: &str) {
        let node = node_id(&mut self.0, id);
        assert_eq!(self.0.post(Event::Press { node }), Verdict::Queued);
        assert_eq!(self.0.run(), Verdict::Accepted);
        sync_snapshot(&mut self.0, &mut self.1);
    }

    fn frame(&mut self, id: &str) -> (f32, f32, f32, f32) {
        node_frame(&mut self.0, &self.1, id)
    }

    fn name(&mut self, id: &str) -> String {
        let node = node_id(&mut self.0, id);
        self.1.name(node).unwrap()
    }

    fn hidden(&mut self, id: &str) -> bool {
        let node = node_id(&mut self.0, id);
        self.1
            .row::<Authored>(node)
            .is_some_and(|(row, _)| row.state & exact_scene::state::HIDDEN != 0)
    }
}

#[test]
fn a_pair_puts_its_value_at_the_far_edge_or_below_the_title() {
    let plan = compile(APP);
    for (column, width, font) in [
        (StyleColumn::Ios, 390., 17.),
        (StyleColumn::Ios, 390., 53.),
        (StyleColumn::Mac, 360., 13.),
        (StyleColumn::Mac, 900., 13.),
    ] {
        let mut app = App::open(&plan, column, width, font);
        for long in [false, true] {
            if long {
                app.press("extend");
            }
            if !(long && column == StyleColumn::Mac) {
                let texts = [app.frame("texts-title"), app.frame("texts-value")];
                let pair = [app.frame("plain-dt"), app.frame("plain-dd")];
                assert_eq!(pair, texts, "as two texts at {width}, {font}, {long}");
            }
            let below = column == StyleColumn::Ios && (long || font == 53.);
            for id in ["plain", "linked", "led"] {
                let row = app.frame(id);
                let title = app.frame(&format!("{id}-dt"));
                let value = app.frame(&format!("{id}-dd"));
                let at = format!("{id} at {width}, {font}, {long}: {row:?} {title:?} {value:?}");
                // The measuring host draws a letter half as wide as its size.
                assert!(title.2 >= 7. * font / 2., "the title keeps its words: {at}");
                assert_eq!(title.3, font, "the title keeps one line: {at}");
                if below {
                    assert_eq!(value.0, title.0, "{at}");
                    assert!(value.1 >= title.1 + title.3, "{at}");
                } else {
                    assert!(value.0 >= title.0 + title.2, "{at}");
                    assert!(value.1 < title.1 + title.3, "{at}");
                }
            }
        }
    }
}

#[test]
fn a_pair_is_one_stop_that_follows_its_value() {
    let plan = compile(APP);
    for column in [StyleColumn::Ios, StyleColumn::Mac] {
        let mut app = App::open(&plan, column, 390., 17.);
        for value in ["Cat", "Dog", LONG] {
            match value {
                "Dog" => app.press("save"),
                LONG => app.press("extend"),
                _ => {}
            }
            assert_eq!(app.name("plain"), format!("Meaning, {value}"));
            assert_eq!(app.name("led-pair"), format!("Meaning, {value}"));
            assert_eq!(app.name("Two"), format!("Two, {value}"));
            // The link's chevron adds nothing.
            assert_eq!(app.name("linked"), format!("Meaning {value}"));
        }
        for id in ["plain", "led"] {
            assert!(app.hidden(&format!("{id}-title")), "{id}");
            assert!(app.hidden(&format!("{id}-value")), "{id}");
        }
    }
}

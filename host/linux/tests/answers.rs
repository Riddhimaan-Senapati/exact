//! An app function's answer given later, and from another thread (LLP 1231 D8).
mod support;
use exact_linux::{Answer, Calls, Host};
use exact_plan::Value;
use std::collections::HashMap;
use std::sync::{mpsc, Arc, Mutex};

const PAGE: &str = r#"type Word = {
  word: string,
}

component App:
  resource first = first() as shape Word else empty()
  resource second = second() as shape Word else empty()
  view:
    column:
      text (pending(first) ? "waiting" : failed(first) ? "failed" : first.word) testId="first"
      text (pending(second) ? "waiting" : failed(second) ? "failed" : second.word) testId="second"
"#;

/// Functions that keep each answer until the test gives it.
#[derive(Clone, Default)]
struct Kept(Arc<Mutex<HashMap<String, Answer>>>);

impl Calls for Kept {
    fn call(&mut self, source: &str, _: &[Value], answer: Answer) {
        self.0.lock().unwrap().insert(source.to_string(), answer);
    }
}

impl Kept {
    /// Give `source`'s answer from another thread, as a worker does.
    fn give(&self, source: &str, word: &'static str) {
        let answer = self.0.lock().unwrap().remove(source).unwrap();
        let worker = move || answer.give(Ok(Value::record(vec![Value::str(word)])));
        std::thread::spawn(worker).join().unwrap();
    }
}

fn boot(kept: &Kept) -> Host<Kept> {
    let plan = contract::compile(PAGE).unwrap_or_else(|e| panic!("{e:?}"));
    let mut host = Host::boot(plan, "/", kept.clone(), (), support::SMALL).unwrap();
    host.frame().unwrap();
    host
}

fn shown(host: &mut Host<Kept>) -> (String, String) {
    host.settle().unwrap();
    host.frame().unwrap();
    (host.text("first").unwrap(), host.text("second").unwrap())
}

#[test]
fn seeded_a_late_answer_changes_the_button_target_without_moving_focus() {
    let source = r#"type Word = { word: string }
component App:
  state saved = "unsaved"
  resource next = next() as shape Word else empty()
  action save:
    saved = next.word
  view:
    column:
      button "Save" id=`save-${next.word}` testId="save" press=save width=100 height=40
      text saved testId="saved"
"#;
    let kept = Kept::default();
    let plan = contract::compile(source).unwrap();
    let mut host = Host::boot(plan, "/", kept.clone(), (), support::SMALL).unwrap();
    host.frame().unwrap();
    host.pointer_down(10., 10.).unwrap();
    let button = host.find("save").unwrap();
    kept.give("next", "later");
    host.settle().unwrap();
    host.frame().unwrap();
    assert_eq!(host.focus(), Some(button));
    assert_eq!(host.find("save-later"), Some(button));
    host.pointer_up(10., 10.).unwrap();
    assert_eq!(host.text("saved").as_deref(), Some("unsaved"));
    host.pointer_down(10., 10.).unwrap();
    host.pointer_up(10., 10.).unwrap();
    assert_eq!(host.text("saved").as_deref(), Some("later"));
}

#[test]
fn seeded_replies_ready_together_wake_the_display_once() {
    for together in [false, true] {
        let kept = Kept::default();
        let mut host = boot(&kept);
        let (wake, wakes) = mpsc::channel();
        host.wake_with(Box::new(move || wake.send(()).unwrap()));
        assert_eq!(shown(&mut host), ("waiting".into(), "waiting".into()));
        assert_eq!(host.unanswered(), 2);
        kept.give("second", "two");
        assert_eq!(wakes.try_recv(), Ok(()));
        if !together {
            assert_eq!(shown(&mut host), ("waiting".into(), "two".into()));
        }
        kept.give("first", "one");
        assert_eq!(wakes.try_iter().count(), usize::from(!together));
        assert_eq!(shown(&mut host), ("one".into(), "two".into()));
        assert_eq!(host.unanswered(), 0);
    }
}

#[test]
fn an_answer_dropped_without_being_given_fails_its_call() {
    let kept = Kept::default();
    let mut host = boot(&kept);
    drop(kept.0.lock().unwrap().remove("first"));
    assert_eq!(shown(&mut host), ("failed".into(), "waiting".into()));
    assert_eq!(host.unanswered(), 1);
}

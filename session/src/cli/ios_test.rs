//! One leased simulator app per admitted case. Only UIKit can supply the observations.
use super::*;
use crate::hosts::journal::TestJournal;
use crate::test_driver::{expect, TestResult};
use contract_syntax::{Span, Step, TestDecl};
use exact_session_host::Host;
use web_test::Problem::{self, Failed, Incomplete};

enum Action<'a> {
    Open(&'a str, bool),
    Input(Record, String),
    Text(&'a str, &'a str),
}

fn admit(test: &TestDecl) -> Result<Vec<(Span, Action<'_>)>, (Span, String)> {
    if !test.hosts.is_empty() && !test.hosts.iter().any(|h| h == "ios") {
        return Err((
            test.span,
            format!("requires a host from {}", test.hosts.join(", ")),
        ));
    }
    let mut opening = (test.span, "/");
    let mut live = false;
    let mut steps = Vec::new();
    for step in &test.steps {
        let action = match step {
            Step::At { location, span } if steps.is_empty() => {
                opening = (*span, location.as_str());
                continue;
            }
            Step::Tap {
                form: contract_syntax::TapForm::Hover,
                ..
            } => {
                return Err((step.span(), "Use a pointer host for hover.".into()));
            }
            Step::ExpectText { target, value, .. } if !target.is_empty() => {
                Action::Text(target, value)
            }
            Step::Drag {
                target,
                dx,
                dy,
                over,
                to: None,
                from: None,
                mouse: false,
                into: None,
                press: None,
                hold: None,
                during,
                path,
                ..
            } if during.is_empty() && path.is_empty() && ((*dx == 0.) != (*dy == 0.)) => {
                let ms = over.unwrap_or(300.);
                if !(1. ..=10000.).contains(&ms) || ms.fract() != 0. {
                    return Err((
                        step.span(),
                        "Give a whole drag duration from 1 to 10000 ms.".into(),
                    ));
                }
                live = true;
                // A finger moves against the change in content offset.
                let by = -(dx + dy);
                if !by.is_finite() {
                    return Err((step.span(), "Give a finite drag distance.".into()));
                }
                let drag = Record::Drag {
                    test_id: target.clone(),
                    by,
                    horizontal: Some(*dy == 0.),
                    duration_ms: ms as u32,
                };
                Action::Input(drag, format!("drag {target} {dx} {dy} over {ms}"))
            }
            _ => {
                let Some((record, name)) = platform_input(step) else {
                    let reason = step.host_refusal("ios").unwrap_or_else(|| {
                        format!("iOS tests do not support this {}. Use at, tap, type, back, a straight scroll drag or expect text.", step.kind())
                    });
                    return Err((step.span(), reason));
                };
                Action::Input(record, name)
            }
        };
        steps.push((step.span(), action));
    }
    steps.insert(0, (opening.0, Action::Open(opening.1, live)));
    Ok(steps)
}

impl Action<'_> {
    fn execute(
        self,
        host: &mut dyn Host,
        journal: &mut Option<TestJournal>,
        inputs: &mut Vec<String>,
    ) -> Result<(), Problem> {
        if matches!(self, Self::Open(_, false)) {
            *journal = Some(TestJournal::new("ios", &json!(host.about().design)));
        }
        let mut send = |record| {
            let answer = match journal {
                Some(log) => log.send(host, record),
                None => host.send(record),
            };
            let value = answer.result.map_err(|e| {
                if e.id == ids::SESSION_NO_TARGET.name {
                    Failed(e.message)
                } else {
                    Incomplete(e.message)
                }
            })?;
            if answer.at.applied != answer.at.presented {
                return Err(Incomplete(
                    "UIKit has not presented the current revision.".into(),
                ));
            }
            Ok((value, answer.at))
        };
        match self {
            Self::Open(url, live) => {
                let record = if live {
                    Record::OpenLive(url.into())
                } else {
                    Record::Open(url.into())
                };
                match send(record)?.0 {
                    Hosted::Opened(Ok(_)) => inputs.push(format!("open {url}")),
                    Hosted::Opened(Err(e)) => {
                        return Err(Failed(format!("open {url}: {}. {}", e.detail, e.fix)))
                    }
                    _ => return Err(Incomplete("No iOS open receipt.".into())),
                }
            }
            Self::Input(record, name) => {
                let drag = matches!(record, Record::Drag { .. });
                match send(record)?.0 {
                    Hosted::Input {
                        verdict: Verdict::Accepted,
                        through: Through::Platform,
                    } if !drag => inputs.push(name),
                    Hosted::Scrolled {
                        through: Through::Platform,
                        ..
                    } if drag => inputs.push(name),
                    Hosted::Input {
                        through: Through::Engine(why),
                        ..
                    } => return Err(Incomplete(format!("{name}: {why}"))),
                    _ => return Err(Incomplete(format!("No UIKit receipt for {name}."))),
                }
            }
            Self::Text(id, expected) => {
                let (Hosted::Texts(parts), at) = send(Record::Texts(id.into()))? else {
                    return Err(Incomplete(format!("No UIKit text for {id:?}.")));
                };
                // UIKit omits blank labels. A missing test ID also returns no texts.
                let actual = if parts.is_empty() {
                    match send(Record::Has(id.into()))? {
                        (Hosted::Has(present), read) if read == at => present.then(String::new),
                        _ => {
                            return Err(Incomplete(format!(
                                "Could not confirm {id:?} on the same frame."
                            )))
                        }
                    }
                } else {
                    Some(parts.concat())
                };
                if let Some(why) = expect::text(id, expected, actual.as_deref(), String::new) {
                    return Err(Failed(why));
                }
            }
        }
        Ok(())
    }
}

pub(super) fn run(launch: &LaunchIos, app: &Path, test: &TestDecl) -> (TestResult, Vec<String>) {
    let mut result = TestResult::default();
    let mut inputs = Vec::new();
    let mut run_case = || -> Result<(), (Span, String)> {
        let steps = admit(test)?;
        let setup = |why: String| (test.span, format!("iOS launch: {why}"));
        if app.is_file() {
            return Err(setup(
                "Put the component in app.contract and run its test file.".into(),
            ));
        }
        let dir = tempfile::tempdir().map_err(|e| setup(e.to_string()))?;
        let mut host = launch(app, dir.path()).map_err(setup)?;
        if host.about().platform.as_deref() != Some("ios") || host.about().host != "ios" {
            result.unknown = Some(setup("The session did not start an iOS host.".into()));
        } else {
            // Live time cannot be replayed. Only a held-clock open starts a journal.
            let mut journal = None;
            for (span, action) in steps {
                let check = matches!(action, Action::Text(..));
                if let Err(error) = action.execute(&mut *host, &mut journal, &mut inputs) {
                    error.record(span, &mut result);
                    if !check || result.unknown.is_some() {
                        break;
                    }
                }
            }
            if result.unknown.is_none() {
                result.checkpoint = journal.map(|log| log.checkpoint());
            }
        }
        let close = host.send(Record::Close);
        drop(host);
        let mut problems = Vec::new();
        match close.result {
            Ok(Hosted::Closed) => {}
            Err(e) => problems.push(e.message),
            _ => problems.push("No iOS close receipt.".into()),
        }
        if let Err(e) = dir.close() {
            problems.push(e.to_string());
        }
        if !problems.is_empty() {
            let (_, why) = result.unknown.get_or_insert((test.span, String::new()));
            *why = format!("{why} iOS cleanup: {}", problems.join(". "))
                .trim()
                .into();
            result.checkpoint = None;
        }
        Ok(())
    };
    if let Err(error) = run_case() {
        result.unknown = Some(error);
    }
    (result, inputs)
}

#[cfg(test)]
mod tests {
    use super::*;
    use exact_session_host::{About, Answer, Revisions, ScrollPosition};

    struct Phone(About, &'static str);

    impl Host for Phone {
        fn about(&self) -> &About {
            &self.0
        }

        fn send(&mut self, record: Record) -> Answer {
            let mut at = Revisions::default();
            let value = match record {
                Record::OpenLive(url) if self.1 != "static" => Hosted::Opened(Ok(url)),
                Record::Open(url)
                    if matches!(self.1, "static" | "blank" | "missing" | "changed") =>
                {
                    Hosted::Opened(Ok(url))
                }
                Record::Texts(_) if matches!(self.1, "blank" | "missing" | "changed") => {
                    Hosted::Texts(Vec::new())
                }
                Record::Has(_) => {
                    if self.1 == "changed" {
                        at.applied = 2;
                        at.presented = 2;
                    }
                    Hosted::Has(self.1 != "missing")
                }
                Record::Texts(id) if id == "title" => {
                    if self.1 == "stale" {
                        at.applied = 1;
                    }
                    Hosted::Texts(vec!["Ti".into(), "tle".into()])
                }
                Record::Type { test_id, text } => {
                    assert_eq!((test_id.as_str(), text.as_str()), ("field", "private"));
                    Hosted::Input {
                        verdict: Verdict::Accepted,
                        through: if self.1 == "engine" {
                            Through::Engine("fallback".into())
                        } else {
                            Through::Platform
                        },
                    }
                }
                Record::Drag {
                    test_id,
                    by,
                    horizontal: Some(false),
                    duration_ms: 120,
                } => {
                    assert_eq!((test_id.as_str(), by), ("list", 42.));
                    Hosted::Scrolled {
                        position: ScrollPosition {
                            offset: 1.,
                            maximum: 20.,
                        },
                        through: Through::Platform,
                    }
                }
                Record::Close if self.1 == "leak" => Hosted::Relaunched,
                Record::Close => Hosted::Closed,
                _ => panic!("unexpected {record:?}"),
            };
            Answer {
                at,
                result: Ok(value),
            }
        }
    }

    #[test]
    fn only_a_presented_ios_answer_and_a_finished_pan_count() {
        let source = r#"test "locale" on ios
  expect text "title" == "Title"
  type "field" "private"
  tap "list" drag 0 -42 over 120
"#;
        for fault in [
            "",
            "wrong",
            "stale",
            "engine",
            "leak",
            "absent",
            "other host",
            "static",
            "blank",
            "missing",
            "changed",
        ] {
            let launch = |_: &Path, _: &Path| -> Result<Box<dyn Host>, String> {
                if fault == "absent" {
                    return Err("No simulator".into());
                }
                let about = About {
                    platform: Some("ios".into()),
                    host: if fault == "other host" { "web" } else { "ios" }.into(),
                    design: "test".into(),
                    refuses: vec![],
                };
                Ok(Box::new(Phone(about, fault)))
            };
            let title = source.split_once("  type").unwrap().0;
            let suite = match fault {
                "wrong" => source.replace("Title", "Other"),
                "static" => title.into(),
                "blank" | "missing" | "changed" => title.replace("Title", ""),
                _ => source.into(),
            };
            let test = contract_syntax::parse(&suite).unwrap().tests.remove(0);
            let (result, inputs) = run(&launch, Path::new("."), &test);
            let complete = matches!(fault, "" | "wrong" | "static" | "blank" | "missing");
            assert_eq!(
                result.unknown.is_none(),
                complete,
                "{fault}: {:?}",
                result.unknown
            );
            assert_eq!(
                result.failures.len(),
                usize::from(matches!(fault, "wrong" | "missing"))
            );
            let replayable = matches!(fault, "static" | "blank" | "missing");
            assert_eq!(result.checkpoint.is_some(), replayable, "{fault}");
            if replayable {
                assert_eq!(inputs, ["open /"]);
            } else if complete {
                assert_eq!(inputs, ["open /", "type field", "drag list 0 -42 over 120"]);
            }
        }
    }
}

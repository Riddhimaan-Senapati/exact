//! The window of a collection copies and learns what the clipboard holds (LLP 1231.000 D29).
use super::*;
use crate::providers::{tests::clipboard_provider, Notice, Package, Presentation, Services};
use exact_module_schema::local::clipboard::{CHANGES, WRITE_HTML, WRITE_URL};
use exact_plan::Plan;
use serde_json::json;
use sha2::{Digest, Sha256};

/// `modules/packages/clipboard/tests/notes`, as its linked program runs it.
pub(in crate::desktop) struct Notes {
    pub input: Sender<Action>,
    pages: Pages,
    last: Option<Frame>,
    handle: Option<std::thread::JoinHandle<Result<(), String>>>,
    _root: tempfile::TempDir,
}

impl Notes {
    pub fn open(connect: impl FnOnce(&Plan, &mut Services)) -> Self {
        let app = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../modules/packages/clipboard/tests/notes");
        let source = app.join("app.contract");
        let contract::PortCompiled::Collection(compiled) =
            contract::compile_path_ported_for_target(&source, "linux").unwrap()
        else {
            panic!("expected a collection")
        };
        let plan = compiled.plan.plan();
        let linked = api::providers::Linked {
            collection: Some(compiled.envelope),
            ..Default::default()
        };
        let described = linked.describe(&app, plan, false).unwrap();
        let bytes = api::encode(&described, plan).unwrap();
        let digest = Sha256::digest(&bytes).into();
        let (opened, plan) = api::providers::decode(&bytes, digest).unwrap();
        let Some(api::Payload::Providers(data)) = &opened.payload else {
            panic!("expected linked modules")
        };
        let envelope = data.envelope().unwrap().unwrap();
        let (schema, grants) = clipboard_provider(&app, &plan);
        let package = Package::clipboard_reader(&schema).unwrap();
        let target = exact_module_schema::Target::Linux;
        let mut calls = Services::start(&plan, vec![package], grants, None, target).unwrap();
        connect(&plan, &mut calls);
        let root = tempfile::tempdir().unwrap();
        let linked: script::Connect =
            Box::new(move |_, input| Ok(script::CollectionCalls::linked(calls, input)));
        let entry = LaunchUrl::default();
        let (input, pages, handle) = start(root.path(), opened, envelope, entry, Some(linked));
        Self {
            input,
            pages,
            last: None,
            handle: Some(handle),
            _root: root,
        }
    }

    /// Whether a frame that has arrived shows `text`.
    pub fn shows(&mut self, text: &str) -> bool {
        while let Ok(frame) = self.pages.try_recv() {
            let frame = frame.unwrap();
            self.input
                .send(Action::Presented(frame.receipt.id))
                .unwrap();
            self.last = Some(frame);
        }
        self.last
            .as_ref()
            .is_some_and(|f| target(f, text).is_some())
    }

    pub fn target(&self, text: &str) -> Target {
        target(self.last.as_ref().unwrap(), text).unwrap()
    }

    fn wait(&mut self, text: &str) -> Target {
        while !self
            .last
            .as_ref()
            .is_some_and(|f| target(f, text).is_some())
        {
            let frame = page(&mut self.pages);
            self.input
                .send(Action::Presented(frame.receipt.id))
                .unwrap();
            self.last = Some(frame);
        }
        self.target(text)
    }

    fn press(&mut self, button: &str) {
        let button = self.wait(button);
        self.input.send(Action::Press(button)).unwrap();
    }
}

impl Drop for Notes {
    fn drop(&mut self) {
        let _ = self.input.send(Action::End);
        let ended = self.handle.take().unwrap().join();
        if !std::thread::panicking() {
            ended.unwrap().unwrap();
        }
    }
}

#[test]
fn a_collection_copies_in_the_order_of_its_press_and_follows_the_kinds() {
    let (tell, notices) = mpsc::channel();
    let mut notes = Notes::open(|_, calls| {
        calls.connect(Box::new(move |notice| tell.send(notice).is_ok()));
        calls.foreground.set(true);
    });
    let next = || notices.recv_timeout(LIMIT).unwrap();
    let read = |operation: &str| -> Presentation {
        let Notice::Read(request) = next() else {
            panic!("expected {operation}")
        };
        assert_eq!(request.operation, operation);
        request
    };
    let mut follows = read(CHANGES);
    let page = follows.sender().unwrap();
    let kinds = |text, url, html| json!({"text": text, "url": url, "html": html, "image": false});
    let _ = page.send(kinds(false, false, false));
    notes.wait("nothing");

    // The engine hands over a `writeText` apart from the other calls.
    notes.press("Copy a message");
    let Notice::Write(_, text) = next() else {
        panic!("expected the text first")
    };
    assert_eq!(text, "replaced by the HTML");
    read(WRITE_HTML).finish(Ok(json!("<b>Tea</b> at four")));
    let _ = page.send(kinds(true, false, true));
    notes.wait("<b>Tea</b> at four");
    notes.wait("text html");

    notes.press("Copy a link");
    read(WRITE_URL).finish(Ok(json!(null)));
    let _ = page.send(kinds(true, true, true));
    notes.wait("text url html");
}

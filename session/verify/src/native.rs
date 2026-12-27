//! Run the app's own TypeScript with a verifier's package model. Each fork, authored
//! example and counterexample starts with the same initial provider state.
use crate::{api::Receipt, Answers, Options, Refusal};
use exact_engine_api::{CallFailure, Reply};
use exact_session::{
    test_driver::{LocalRequest, NativeAnswers},
    Carrying, Issued, ModuleWorker,
};
use std::sync::{Arc, Mutex};

/// A verifier-owned provider for package calls made by app.ts. Requests and replies use
/// encoded plan values. Providing answers alone does not establish protocol coverage.
pub trait NativeModel: Send {
    fn call(&mut self, request: LocalRequest) -> Result<Vec<u8>, CallFailure>;
    /// Include everything that can affect a future reply.
    fn state_key(&self) -> Vec<u8>;
}

pub(crate) type Open = Arc<dyn Fn() -> Box<dyn NativeModel> + Send + Sync>;

/// Open an independent model for each session. Explicit answers in a test take precedence.
pub fn verify_with_native<M: NativeModel + 'static>(
    app: &std::path::Path,
    options: &Options,
    carrying: Carrying,
    open: impl Fn() -> M + Send + Sync + 'static,
) -> Result<Receipt, Refusal> {
    crate::run(app, options, carrying, crate::Provider::Native(Arc::new(move || Box::new(open()))))
}

type Model = Arc<Mutex<Box<dyn NativeModel>>>;

pub(crate) fn bind(model: Model) -> NativeAnswers {
    Box::new(move |request| model.lock().unwrap().call(request))
}

pub(crate) struct Native {
    pub worker: ModuleWorker,
    pub model: Model,
    pub open: Open,
}

impl Answers for Native {
    fn answer(&mut self, _: &str, _: &[u8]) -> Reply {
        unreachable!("app.ts calls have a target")
    }
    fn issued(&mut self, issued: Issued, source: &str, args: &[u8]) -> Option<Reply> {
        (self.worker)(issued, source.to_owned(), args.to_vec())
    }
    fn stateful(&self, _: &str) -> bool {
        true
    }
    fn reads_target(&self) -> bool {
        true
    }
    fn reset(&mut self) {
        *self.model.lock().unwrap() = (self.open)();
    }
    fn state_key(&self) -> Option<Vec<u8>> {
        Some(self.model.lock().unwrap().state_key())
    }
}

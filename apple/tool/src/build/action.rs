//! What one build does with its product.
use super::*;

pub(super) enum BuildAction<'a> {
    Embed {
        compiled: Option<Box<(exact_plan::Plan, contract::SourceMap)>>,
        out: &'a Path,
        swift: &'a mut EmbeddedSwift,
    },
    Compile,
    Link,
    LinkWithLaunchAudit(&'a Path),
    /// Link the product with a session archive of its own (LLP 1190 C8).
    LinkOwn(core_product::Own),
    LinkPath {
        core: bool,
        out: Option<&'a Path>,
    },
    LinkSimulatorApp,
    /// Whether it is for this machine alone, after the directory that takes it.
    ModuleHost(&'a Path, bool),
    /// Link that product again, with the host's launch mark compiled in.
    LinkObserved(core_product::Own),
    LinkOrigin,
    LinkOriginProbe(origin_product::Probe<'a>),
    #[cfg(test)]
    OriginLinkSeed {
        origin: bool,
        out: &'a Path,
        edit: &'a origin_product_tests::LinkEdit<'a>,
    },
    /// Report the Swift that a build would compile, and stop there.
    #[cfg(test)]
    ListSwift(&'a BuildAction<'a>, &'a mut prebuilt_reader_tests::Linked),
    LinkImageFieldProbe,
    LinkScrollOnlyAutomationSeed,
    RecordSwift {
        selection: &'a mut String,
        archive: Option<&'a Path>,
    },
    PrepareAndLink(fn(bool) -> Result<PathBuf>),
}

/// Files and Swift compilation conditions for an app that links its own session.
#[derive(Default)]
pub struct EmbeddedSwift {
    pub sources: Vec<PathBuf>,
    pub defines: Vec<String>,
}

/// Select the UIKit presenters for a checked plan. The caller owns the session,
/// launch, appLinks, transport and final link. Select the fold implementation with
/// [super::fold_sdk_source] once the SDK path is known.
pub fn embedded_swift(
    app_dir: &Path,
    compiled: (exact_plan::Plan, contract::SourceMap),
    out: &Path,
) -> Result<EmbeddedSwift> {
    let mut swift = EmbeddedSwift::default();
    build_at(
        Options::release(false),
        ("embedded", &app_dir.join("app.contract")),
        false,
        false,
        None,
        BuildAction::Embed {
            compiled: Some(Box::new(compiled)),
            out,
            swift: &mut swift,
        },
        None,
    )?;
    Ok(swift)
}

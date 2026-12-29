//! The widgets a Mac app can offer on the desktop (LLP 1126.001 WP16).
use super::{Entries, IntentTarget, INTENTS, NAME};
use exact_plan::Plan;
use serde_json::Value;
use std::{collections::BTreeMap, fs, path::Path, sync::Arc};

#[derive(Debug)]
pub struct MacWidgets {
    entries: Entries,
    kinds: Vec<contract::EntityKind>,
    refreshes: BTreeMap<String, Arc<[u8]>>,
    app_swift: String,
}

/// Compile only the entries the Mac can display, before linking either executable.
pub fn select(app_dir: &Path, plan: &Plan) -> Result<Option<MacWidgets>, String> {
    let mut manifest = contract::Manifest::read(app_dir)?;
    let Some(Value::Array(widgets)) = manifest.json.get_mut("widgets") else {
        return Ok(None);
    };
    widgets.retain_mut(|widget| {
        // Manifest::read has already checked the object and each WidgetKit family.
        widget.as_object_mut().unwrap().remove("watchFamilies");
        let families = widget["families"].as_array_mut().unwrap();
        families.retain(|f| f.as_str().unwrap().starts_with("system"));
        !families.is_empty()
    });
    if widgets.is_empty() {
        return Ok(None);
    }
    if app_dir.join("delivery.json").is_file() {
        return Err(
            "Mac widget plans ship in the app extension. Remove delivery.json or the Mac widgets."
                .into(),
        );
    }
    let object = manifest.json.as_object_mut().unwrap();
    object.remove("live_activities");
    object.remove("watch");
    let widgets = manifest.widgets()?;
    if let Some(widget) = widgets.iter().find(|w| w.requires_secrets) {
        return Err(format!(
            "Widget {} requires secrets. Mac widgets cannot access the app's keychain. \
             Remove this widget or use a refresh that needs no secrets and omit requiresSecrets.",
            widget.kind
        ));
    }
    let entries = super::entries(app_dir, &manifest).map_err(|e| e.to_string())?;
    let (saved, offered) =
        super::saved_values(&entries, &manifest, plan).map_err(|e| e.to_string())?;
    let standalone: Vec<_> = widgets
        .iter()
        .filter(|w| !saved.iter().any(|row| row.kind == w.kind))
        .collect();
    let app_swift = if saved.is_empty() && offered.is_empty() {
        String::new()
    } else {
        super::values_swift(&widgets, saved, offered)
    };
    let mut refreshes = BTreeMap::new();
    if !standalone.is_empty() {
        let names = standalone
            .iter()
            .map(|w| {
                format!(
                    "{} (`{}(now: number): {{ date: number, props: {} }}[]`)",
                    w.kind, w.refresh, w.props
                )
            })
            .collect::<Vec<_>>()
            .join(", ");
        let code = compile_refreshes(app_dir, &entries, plan).map_err(|why| {
            format!(
                "Mac widget refresh {names}: {why} Export the refresh from app.ts without grants, \
             network access or secrets. Use Unix milliseconds for both times. \
             Alternatively, set `refresh` to the name of a root app value."
            )
        })?;
        for widget in standalone {
            probe(&entries[&widget.kind].plan, &code).map_err(|why| {
                format!(
                    "Mac widget {}: `{}` in app.ts failed at Unix time zero. \
                 Return the declared list of dated {} values. {why}",
                    widget.kind, widget.refresh, widget.props
                )
            })?;
            refreshes.insert(widget.kind.clone(), Arc::clone(&code));
        }
    }
    Ok(Some(MacWidgets {
        entries,
        kinds: manifest.entity_kinds(&widgets)?,
        refreshes,
        app_swift,
    }))
}

fn compile_refreshes(dir: &Path, entries: &Entries, app: &Plan) -> Result<Arc<[u8]>, String> {
    use exact_js_ts_build::{build_app, check_app_grants, compile_to_ibc, BuildMode, BuildRequest};
    let text =
        fs::read_to_string(dir.join("app.ts")).map_err(|e| format!("Cannot read app.ts: {e}."))?;
    if check_app_grants(&text)
        .map_err(|e| e.message)?
        .is_some_and(|g| !g.lines.trim().is_empty())
    {
        return Err("Remove the grants from app.ts.".into());
    }
    let sources = contract::snapshot::source_plan(entries, app)?;
    let bundle = build_app(
        &BuildRequest {
            app_dir: dir,
            entry_file: "app.ts",
            contract_dts: &contract::typescript(&sources)?,
            expected_sources: &exact_core_plan::app_sources(&sources),
            dep_root: None,
            grants: Default::default(),
            mode: BuildMode::Release,
        },
        &Default::default(),
    )?;
    if bundle.needs_host_capabilities() {
        return Err("Remove host capabilities and exact: imports from app.ts.".into());
    }
    Ok(compile_to_ibc(&bundle)?.into())
}

fn probe(plan: &Plan, code: &[u8]) -> Result<(), String> {
    use exact_js_ibex::{signatures_from_plan, IbexRuntime};
    let source = plan.source(
        plan.snapshot_refresh
            .expect("a compiled widget has a refresh"),
    );
    let signatures = signatures_from_plan(plan).map_err(|e| e.to_string())?;
    let name = plan.str(source.name);
    if !signatures.contains_key(name) {
        return Err("Choose a refresh name outside the reserved `exact` prefix.".into());
    }
    let config = exact_js_api::EngineConfig {
        memory_limit_bytes: 8 << 20,
        runaway_timeout_ms: 500,
        grant_limit: Some(Default::default()),
        ..Default::default()
    };
    let mut runtime = IbexRuntime::from_bytecode("widget.ibc", code.to_vec(), signatures, config)
        .map_err(|e| e.to_string())?;
    let value = runtime
        .call(name, &[exact_plan::Value::Number(0.0)])
        .map_err(|e| e.to_string())?;
    if !value.conforms(plan, source.ty) {
        return Err("The returned value does not match the refresh signature.".into());
    }
    Ok(())
}

impl MacWidgets {
    /// The app and extension typecheck the same exports of app.ts.
    pub fn source_plan(&self, plan: &Plan) -> Result<Plan, String> {
        contract::snapshot::source_plan(&self.entries, plan)
    }

    pub fn has_refresh(&self) -> bool {
        !self.refreshes.is_empty()
    }

    pub fn saves_values(&self) -> bool {
        !self.app_swift.is_empty()
    }

    /// The app's table of values and choice rows to save.
    pub fn app_swift(&self) -> &str {
        &self.app_swift
    }

    /// Package the plans and return the Swift driver arguments and whether to extract App Intents.
    pub fn module(
        &self,
        work: &Path,
        resources: &Path,
        sdk: &str,
        triple: &str,
    ) -> Result<(Vec<String>, bool), String> {
        super::write_plans(resources, &self.entries).map_err(|e| e.to_string())?;
        for (kind, code) in &self.refreshes {
            // The drawing session opens an ordinary plan. Only the refresh reader
            // admits a snapshot, and checks its entry against the prefixed kind.
            let mut snapshot = format!("{kind}\0").into_bytes();
            snapshot.extend(self.entries[kind].plan.encode());
            fs::write(resources.join(format!("{kind}.refresh")), snapshot)
                .map_err(|e| e.to_string())?;
            fs::write(resources.join(format!("{kind}.ibc")), code).map_err(|e| e.to_string())?;
        }
        let (mut args, choices) =
            super::module(work, &self.entries, &self.kinds, "macosx", sdk, triple)
                .map_err(|e| e.to_string())?;
        if choices {
            fs::write(work.join("protocols.json"), INTENTS).map_err(|e| e.to_string())?;
            super::collect_values(work, &mut args, "widget", "protocols.json");
        }
        Ok((args, choices))
    }
}

/// Write the Edit Widget metadata after linking a configurable widget extension.
pub fn extract(
    work: &Path,
    resources: &Path,
    sdk: &str,
    triple: &str,
    minimum_os: &str,
) -> Result<(), String> {
    IntentTarget {
        out: work,
        sdk,
        platform: "macOS",
        minimum_os,
        triple,
        bundle: resources,
        executable: None,
    }
    .write(NAME, "widget", &[work.join("Declared.swift")])
    .map_err(|e| e.to_string())
}

#[cfg(test)]
#[path = "mac_tests.rs"]
mod tests;

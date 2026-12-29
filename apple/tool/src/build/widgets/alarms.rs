use super::*;

pub(in crate::build) fn package(
    ctx: &native_views::local::Build<'_>,
    opts: &mut exact_apple_stamp::plist::PlistOptions,
    manifest: &contract::Manifest,
    entitlements: &exact_apple_stamp::plist::Entitlements,
    simulator: bool,
) -> Result<()> {
    reject_if!(["widgets","live_activities","controls"].iter().any(|key|manifest.json.get(key).is_some())||own::folder(manifest).is_some() =>
        "The alarm countdown needs its own WidgetKit extension. This host cannot combine it with a second widget bundle.");
    reject_if!(!opts.usage_descriptions.get("NSAlarmKitUsageDescription").is_some_and(|s|!s.trim().is_empty()) =>
        "Give device.alarms a purpose in apple.permissions.NSAlarmKitUsageDescription.");
    let bundle = ctx.resources.join(EXTENSION);
    let executable = bundle.join(NAME);
    let info = extension_info(opts, simulator);
    publication::prepare_extension(&bundle, &info)?;
    let mut args = strings(&["--sdk", ctx.sdk_name]);
    args.extend(swift_link::optimized_module(NAME, "6", ctx.sdk, ctx.triple));
    source_paths(&mut args, ctx.cache, ctx.sdk);
    for (name, source) in [
        (
            "Alarm.swift",
            include_str!("../../../../widgets/Alarm.swift"),
        ),
        (
            "AlarmAttributes.swift",
            include_str!(
                "../../../../../modules/schema/src/local/install/alarms/AlarmAttributes.swift"
            ),
        ),
    ] {
        let path = ctx.out.join(name);
        fs::write(&path, source)?;
        args.push(path.display().to_string());
    }
    args.extend(strings(&[
        "-Xlinker",
        "-weak_framework",
        "-Xlinker",
        "AlarmKit",
        "-o",
        &executable.display().to_string(),
    ]));
    let sections = swift_link::link_extension(
        &mut args,
        &bundle,
        simulator,
        &entitlements.alarm_extension(manifest),
    )?;
    run_swift(&args, ctx.cache)?;
    sections.remove()?;
    publication::finish_extension(&bundle, &executable, simulator)?;
    opts.live_activities = true;
    opts.flags.insert("ExactAlarmCountdown");
    Ok(())
}

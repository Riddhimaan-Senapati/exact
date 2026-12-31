//! The redirects that a picture follows (LLP 1240.003 D1).

#[test]
fn macos_and_ios_follow_five_picture_redirects_to_https() {
    let part = |text: &str, from: &str, to: &str| {
        let start = text.find(from).unwrap();
        text[start..start + text[start..].find(to).unwrap()].to_owned()
    };
    let app_kit = include_str!("../../swift/Images.swift");
    let ui_kit = include_str!("../../../../apple/image-pipeline/ImageDecodeScheduler.swift");
    let remote = part(app_kit, "func loadRemote(", "private func fail(");
    assert!(remote.contains("if !redirected,\n            let meta = Self.parseDiskMeta("));
    super::run_appkit(&[
        include_str!("../../../../apple/image-pipeline/ImagePixels.swift"),
        &part(
            app_kit,
            "final class MacImageSessionDelegate",
            "private func fittedSize",
        ),
        &part(
            ui_kit,
            "final class ImageSessionDelegate",
            "final class NearbyImageInterests",
        ),
        "func compactMacDict<K, V>(_ dict: inout [K: V], floor: Int) {}",
        include_str!("redirects.swift"),
    ]);
}

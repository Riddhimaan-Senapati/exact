import ExactAppModules
import ExactModules
import UIKit

final class ExactAppIconModule: ExactModule {
  private let names =
    Bundle.main.object(forInfoDictionaryKey: "ExactAlternateIcons") as? [String] ?? []

  private func current() -> AppIcon {
    let app = UIApplication.shared
    let icon = app.alternateIconName
    return AppIcon(
      available: app.supportsAlternateIcons && (!names.isEmpty || icon != nil),
      icon: icon, icons: names)
  }

  func appIcon(context _: CallContext, args _: ExactAppIcon_AppIconArgs) async throws -> AppIcon {
    current()
  }

  func setAppIcon(context call: CallContext, args: ExactAppIcon_SetAppIconArgs) async throws
    -> AppIcon
  {
    guard call.userActivation && call.foreground else { throw ModuleCallError.presentationRefused }
    if let name = args.icon, !names.contains(name) {
      throw ModuleCallError.invalidArgument(
        field: "icon", detail: "app.json has no alternate icon named \(name)")
    }
    let before = current()
    guard before.available else {
      throw ModuleCallError.declaredRefusal(reason: "Alternate icons are unavailable.")
    }
    guard args.icon != before.icon else { return before }
    try await UIApplication.shared.setAlternateIconName(args.icon)
    return current()
  }
}

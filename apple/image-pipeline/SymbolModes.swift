func symbolModes(
  _ style: ExactSceneImageStyle, _ tint: SymbolInk?, _ paint: SymbolConfig?, _ name: String,
  _ owner: AnyObject?
) -> SymbolConfig? {
  guard #available(iOS 26, macOS 26, tvOS 26, visionOS 26, *) else { return paint }
  let variable = style.symbol_rendering >> 5 & 3
  let color = style.symbol_rendering >> 7 & 3
  guard variable != 0 || color != 0 else { return paint }

  // A template tint applied after drawing would flatten the gradient.
  var config = paint ?? tint.map { SymbolConfig(hierarchicalColor: $0) }
  if variable != 0 {
    let draw = variable == 2 && SymbolDrawingSupport.check(name, owner)
    let mode = SymbolConfig(variableValueMode: draw ? .draw : .color)
    config = config?.applying(mode) ?? mode
  }
  if color != 0 {
    let mode = SymbolConfig(colorRenderingMode: color == 2 ? .gradient : .flat)
    config = config?.applying(mode) ?? mode
  }
  return config
}

// A symbol without draw layers ignores the level in draw mode. Neither host exposes
// the layer metadata. Compare the two endpoints once per mounted symbol.
@available(iOS 26, macOS 26, tvOS 26, visionOS 26, *)
private final class SymbolDrawingSupport {
  let source: String
  let draws: Bool

  static func check(_ source: String, _ owner: AnyObject?) -> Bool {
    let key = Unmanaged.passUnretained(SymbolDrawingSupport.self as AnyObject).toOpaque()
    if let owner, let last = objc_getAssociatedObject(owner, key) as? SymbolDrawingSupport,
      last.source == source
    {
      return last.draws
    }
    let support = SymbolDrawingSupport(source)
    if let owner {
      objc_setAssociatedObject(owner, key, support, .OBJC_ASSOCIATION_RETAIN_NONATOMIC)
    }
    return support.draws
  }

  init(_ source: String) {
    self.source = source
    let name = source.hasPrefix("sf/") ? String(source.dropFirst(3)) : source
    let config = SymbolConfig(pointSize: 16, weight: .regular)
      .applying(SymbolConfig(variableValueMode: .draw))
    func pixels(_ level: Double) -> Data? {
      #if canImport(UIKit)
        return symbolNamed(name) {
          UIImage(systemName: $0, variableValue: level, configuration: config)
        }?.pngData()
      #else
        return symbolNamed(name) {
          NSImage(systemSymbolName: $0, variableValue: level, accessibilityDescription: nil)
        }?.withSymbolConfiguration(config)?.tiffRepresentation
      #endif
    }
    draws = pixels(0) != pixels(1)
  }
}

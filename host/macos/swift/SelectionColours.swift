import AppKit

private func isMacSelection(_ light: UInt32, _ dark: UInt32) -> Bool {
  dark == 0 && (light == macSelectedItem || light == macSelectedItemText)
}

@MainActor func macSelectionColour(_ view: NSView, _ light: UInt32, _ dark: UInt32) -> CGColor? {
  guard isMacSelection(light, dark) else { return nil }
  let active = (view.window as? ExactWindow)?.sessionView?.isWindowKey ?? false
  let colour: NSColor
  if light == macSelectedItem {
    colour = active ? .selectedContentBackgroundColor : .unemphasizedSelectedContentBackgroundColor
  } else {
    colour = active ? .alternateSelectedControlTextColor : .unemphasizedSelectedTextColor
  }
  var resolved: CGColor?
  macViewAppearance(view).performAsCurrentDrawingAppearance { resolved = colour.cgColor }
  return resolved
}

// A key change leaves the scene and the appearance unchanged. Both layer caches
// need invalidation even when the app has no page focus subscription.
@MainActor func refreshSelectionColours(_ host: SessionView) {
  guard let scene = host.snapshot else { return }
  for (id, view) in host.views {
    if let paint: ExactScenePaint = scene.row(id, .paint),
      isMacSelection(paint.background_light, paint.background_dark)
    {
      (view as? SceneBoxView)?.invalidateLayer()
      view.needsDisplay = true
    }
    if let ink: ExactSceneTextColour = scene.row(id, .textcolour),
      isMacSelection(ink.light, ink.dark)
    {
      ((view as? SceneLinkTextView)?.textView ?? view as? SceneBitmapView)?.invalidateDisplay()
    }
  }
}

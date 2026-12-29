extension ExactMacAppDelegate {
  @MainActor func exerciseWindow() {
    applicationDidFinishLaunching(Notification(name: NSApplication.didFinishLaunchingNotification))
    guard let window, let host = sessionView else { fatalError("missing window") }
    func until(_ label: String, _ ready: () -> Bool) {
      let deadline = Date().addingTimeInterval(10)
      while !ready() {
        if Date() > deadline { fatalError("waiting for \(label)") }
        RunLoop.main.run(mode: .default, before: Date().addingTimeInterval(0.02))
      }
    }
    func count() -> String? {
      host.testIds.first { $0.value == "count" }.flatMap { host.snapshot?.text($0.key) }
    }
    window.setContentSize(NSSize(width: 920, height: 500))
    until("reader") { count() == "0" && window.toolbar != nil }
    guard let groups = window.toolbar?.items as? [NSToolbarItemGroup],
      groups.map(\.label) == ["Text size", "Spacing"],
      groups.map(\.controlRepresentation) == [.automatic, .collapsed]
    else { fatalError("missing adaptive or compact group") }
    func controls(_ view: NSView) -> [NSControl] {
      if view.isHidden { return [] }
      if let control = view as? NSControl { return [control] }
      return view.subviews.flatMap { controls($0) }
    }
    window.layoutIfNeeded()
    let visible = controls(window.contentView!.superview!)
    guard let strip = visible.compactMap({ $0 as? NSSegmentedControl }).first,
      let buttons = strip.cell?.accessibilityChildren() as? [NSAccessibilityProtocol],
      let compact = visible.compactMap({ $0 as? NSPopUpButton }).first(where: {
        $0.accessibilityLabel() == "Spacing"
      })
    else { fatalError("missing toolbar controls") }
    precondition(buttons.map { $0.accessibilityLabel() } == ["Smaller", "Reset", "Larger"])
    precondition(buttons.map { $0.isAccessibilityEnabled() } == [false, true, true])
    precondition(compact.menu?.items.map(\.isEnabled) == [false, true, true])
    for (index, group) in groups.enumerated() {
      precondition(group.selectionMode == .momentary)
      precondition(group.subitems.map(\.label) == ["Smaller", "Reset", "Larger"])
      precondition(group.subitems.map(\.isEnabled) == [false, true, true])
      if index == 0 {
        _ = buttons[1].accessibilityPerformPress()
      } else {
        compact.menu!.performActionForItem(at: 1)
      }
      until("one Reset") { count() == String(index + 1) }
      precondition(!group.isSelected(at: 1) && !strip.isSelected(forSegment: 1))
    }
    window.setContentSize(NSSize(width: 310, height: 500))
    window.layoutIfNeeded()
    let menu = groups[0].menuFormRepresentation!.submenu!
    precondition(menu.items.map(\.isEnabled) == [false, true, true])
    menu.performActionForItem(at: 1)
    until("overflow Reset") { count() == "3" }
    window.becomeKey()
    guard let id = host.testIds.first(where: { $0.value == "format" })?.key,
      host.triggerContextMenu(for: id, at: .zero),
      let menus = host.menuHostStorage as? MacMenuHost,
      let context = menus.activeContextMenu, context.items.map(\.title) == ["Text size"],
      let submenu = context.items.first?.submenu
    else { fatalError("missing Text size submenu") }
    precondition(submenu.items.map(\.isEnabled) == [false, true, true])
    submenu.performActionForItem(at: 1)
    until("submenu Reset") { count() == "4" }
  }
}

extension ExactMacAppDelegate {
  @MainActor func exerciseWindow() {
    applicationDidFinishLaunching(Notification(name: NSApplication.didFinishLaunchingNotification))
    guard let window, let host = sessionView,
      let sidebar = window.contentViewController as? MacTabSidebar
    else { fatalError("missing window or sidebar") }
    let test = SidebarChecks(window: window, host: host, sidebar: sidebar)
    let key: @convention(block) (AnyObject) -> Bool = { _ in true }
    class_replaceMethod(
      ExactWindow.self, #selector(getter: NSWindow.isKeyWindow), imp_implementationWithBlock(key),
      "B@:")
    window.appearance = NSAppearance(named: .aqua)
    window.orderFrontRegardless()
    let full = window.contentLayoutRect.width
    window.layoutIfNeeded()

    expect(
      macCustomSidebarPane(host) != nil && test.edge >= 160 && host.bounds.width == full - test.edge,
      "custom sidebar did not mount: edge=\(test.edge), host=\(host.bounds), full=\(full)")
    RunLoop.main.run(until: Date().addingTimeInterval(0.25))
    expect(
      macCustomSidebarPane(host) != nil && !sidebar.splitViewItems[0].isCollapsed
        && test.edge >= 160 && host.bounds.width == full - test.edge,
      "custom sidebar retired after update_owner: edge=\(test.edge), host=\(host.bounds)")
    let bar: [NSToolbarItem.Identifier] = [.toggleSidebar, .sidebarTrackingSeparator]
    expect(test.items == bar, "toolbar items \(test.items)")
    guard let pane = macCustomSidebarPane(host) else { fatalError("missing custom pane") }
    guard let navSpaces = test.view("nav-Spaces") else { fatalError("missing nav-Spaces") }
    expect(navSpaces.isDescendant(of: pane), "nav-Spaces is not inside native sidebar pane")
    let topInPane = navSpaces.convert(navSpaces.bounds, to: pane).minY
    expect(
      topInPane >= pane.safeAreaInsets.top,
      "sidebar content overlaps titlebar safe area: minY=\(topInPane), safeTop=\(pane.safeAreaInsets.top)")
    if let root = window.contentView {
      root.layoutSubtreeIfNeeded()
      if let rep = root.bitmapImageRepForCachingDisplay(in: root.bounds) {
        root.cacheDisplay(in: root.bounds, to: rep)
        if let png = rep.representation(using: .png, properties: [:]) {
          try! png.write(to: URL(fileURLWithPath: "custom-sidebar.png"), options: .atomic)
        }
      }
    }

    test.press("nav-Spaces")
    test.press("sidebar-bump")
    expect(host.postScriptText(test.id("sidebar-note")!, "hello"), "sidebar input failed")
    RunLoop.main.run(until: Date().addingTimeInterval(0.15))
    let texts = host.snapshot?.all.compactMap { host.snapshot?.text($0) } ?? []
    expect(
      texts.contains("Spaces") && texts.contains("Clicks from sidebar: 1")
        && texts.contains("Note: hello") && macCustomSidebarPane(host) != nil
        && !sidebar.splitViewItems[0].isCollapsed,
      "sidebar interaction failed: texts=\(texts), collapsed=\(sidebar.splitViewItems[0].isCollapsed)")

    sidebar.toggleSidebar(nil)
    expect(
      sidebar.splitViewItems[0].isCollapsed && host.bounds.width == full,
      "collapse failed: width=\(host.bounds.width), full=\(full)")
    sidebar.toggleSidebar(nil)
    expect(
      !sidebar.splitViewItems[0].isCollapsed && host.bounds.width == full - test.edge,
      "restore failed: width=\(host.bounds.width)")
    window.close()
    exit(0)
  }
}

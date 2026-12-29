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
    window.appearance = NSAppearance(named: .darkAqua)
    window.orderFrontRegardless()
    let full = window.contentLayoutRect.width
    window.layoutIfNeeded()

    let right: () -> CGFloat = {
      sidebar.splitViewItems.count > 2 ? sidebar.splitViewItems[2].viewController.view.frame.width : 0
    }
    expect(
      macCustomSidebarPane(host) != nil && test.edge >= 160
        && abs(host.bounds.width - (full - test.edge - right())) <= 2,
      "custom sidebar did not mount: edge=\(test.edge), right=\(right()), host=\(host.bounds), full=\(full)")
    RunLoop.main.run(until: Date().addingTimeInterval(0.3))
    expect(
      macCustomSidebarPane(host) != nil && !sidebar.splitViewItems[0].isCollapsed
        && test.edge >= 160 && abs(host.bounds.width - (full - test.edge - right())) <= 2,
      "custom sidebar retired after update_owner: edge=\(test.edge), right=\(right()), host=\(host.bounds)")
    let bar: [NSToolbarItem.Identifier] = [.toggleSidebar, .sidebarTrackingSeparator]
    expect(test.items == bar, "toolbar items \(test.items)")
    guard let pane = macCustomSidebarPane(host) else { fatalError("missing custom pane") }
    guard let navSunset = test.view("nav-Sunset") else { fatalError("missing nav-Sunset") }
    expect(navSunset.isDescendant(of: pane), "nav-Sunset is not inside native sidebar pane")
    let topInPane = navSunset.convert(navSunset.bounds, to: pane).minY
    expect(
      topInPane >= pane.safeAreaInsets.top,
      "sidebar content overlaps titlebar safe area: minY=\(topInPane), safeTop=\(pane.safeAreaInsets.top)")
    expect(test.view("inspector-panel") != nil, "missing native inspector panel")
    expect(test.view("figures-canvas") != nil, "missing figures canvas")

    if let root = window.contentView {
      root.layoutSubtreeIfNeeded()
      if let rep = root.bitmapImageRepForCachingDisplay(in: root.bounds) {
        root.cacheDisplay(in: root.bounds, to: rep)
        if let png = rep.representation(using: .png, properties: [:]) {
          try! png.write(to: URL(fileURLWithPath: "custom-sidebar.png"), options: .atomic)
        }
      }
    }

    test.press("nav-Sunset")
    test.press("sidebar-rings")
    expect(host.postScriptText(test.id("sidebar-note")!, "hello"), "sidebar input failed")
    RunLoop.main.run(until: Date().addingTimeInterval(0.15))
    let texts = host.snapshot?.all.compactMap { host.snapshot?.text($0) } ?? []
    expect(
      texts.contains("Sunset Geometry") && texts.contains("Figure Layers: 4")
        && texts.contains("hello") && texts.contains("Active Palette: Sunset")
        && macCustomSidebarPane(host) != nil && !sidebar.splitViewItems[0].isCollapsed,
      "sidebar/inspector interaction failed: texts=\(texts), collapsed=\(sidebar.splitViewItems[0].isCollapsed)")

    sidebar.toggleSidebar(nil)
    RunLoop.main.run(until: Date().addingTimeInterval(0.45))
    window.layoutIfNeeded()
    let collapsedFull = window.contentLayoutRect.width
    expect(
      sidebar.splitViewItems[0].isCollapsed
        && abs(host.bounds.width - (collapsedFull - right())) <= 2,
      "collapse failed: width=\(host.bounds.width), collapsedFull=\(collapsedFull), full=\(full), right=\(right())")
    sidebar.toggleSidebar(nil)
    RunLoop.main.run(until: Date().addingTimeInterval(0.45))
    window.layoutIfNeeded()
    let restoredFull = window.contentLayoutRect.width
    expect(
      !sidebar.splitViewItems[0].isCollapsed
        && abs(host.bounds.width - (restoredFull - test.edge - right())) <= 2,
      "restore failed: width=\(host.bounds.width), restoredFull=\(restoredFull)")
    window.close()
    exit(0)
  }
}

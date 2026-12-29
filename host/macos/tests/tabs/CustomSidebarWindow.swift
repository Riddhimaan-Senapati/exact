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

    expect(
      macCustomSidebarPane(host) != nil && test.edge >= 160
        && abs(host.bounds.width - (full - test.edge)) <= 2,
      "custom sidebar did not mount: edge=\(test.edge), host=\(host.bounds), full=\(full)")
    RunLoop.main.run(until: Date().addingTimeInterval(0.3))
    expect(
      macCustomSidebarPane(host) != nil && !sidebar.splitViewItems[0].isCollapsed
        && !sidebar.splitViewItems[0].canCollapse
        && test.edge >= 160 && abs(host.bounds.width - (full - test.edge)) <= 2,
      "custom sidebar retired after update_owner: edge=\(test.edge), host=\(host.bounds)")
    expect(test.items.isEmpty, "unexpected forced toolbar items \(test.items)")
    guard let pane = macCustomSidebarPane(host) else { fatalError("missing custom pane") }
    guard let navHome = test.view("nav-Home") else { fatalError("missing nav-Home") }
    expect(navHome.isDescendant(of: pane), "nav-Home is not inside native sidebar pane")
    let topInPane = navHome.convert(navHome.bounds, to: pane).minY
    expect(
      topInPane >= pane.safeAreaInsets.top,
      "sidebar content overlaps titlebar safe area: minY=\(topInPane), safeTop=\(pane.safeAreaInsets.top)"
    )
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

    expect(host.postScriptText(test.id("sidebar-search")!, "hello"), "sidebar input failed")
    RunLoop.main.run(until: Date().addingTimeInterval(0.15))
    expect(
      macCustomSidebarPane(host) != nil && !sidebar.splitViewItems[0].isCollapsed,
      "sidebar collapsed unexpectedly")
    window.close()
    exit(0)
  }
}

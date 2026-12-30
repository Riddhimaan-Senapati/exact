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
    expect(test.items.isEmpty, "unexpected forced toolbar items \(test.items)")
    guard let pane = macCustomSidebarPane(host) else { fatalError("missing custom pane") }
    guard let navHome = test.view("nav-Home") else { fatalError("missing nav-Home") }
    expect(navHome.isDescendant(of: pane), "nav-Home is not inside native sidebar pane")
    guard let search = test.view("sidebar-search") as? NSTextField else {
      fatalError("missing search field")
    }
    expect(
      search.isDescendant(of: pane) && pane.safeAreaInsets.top > 0
        && search.convert(search.bounds, to: pane).minY >= pane.safeAreaInsets.top
        && navHome.convert(navHome.bounds, to: pane).minY >= pane.safeAreaInsets.top
        && !sidebar.splitViewItems[0].canCollapse,
      "sidebar controls overlap the title bar or the pane can collapse")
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
    expect(search.stringValue == "hello", "the search field did not show the edit")
    expect(
      macCustomSidebarPane(host) === pane && !sidebar.splitViewItems[0].isCollapsed
        && abs(host.bounds.width - (full - test.edge)) <= 2,
      "sidebar collapsed unexpectedly")
    window.close()
    exit(0)
  }
}

    if !visible {
      window.resignKey()
      func point(_ name: String) {
        guard let id = find(name), let view = host.views[id] else { fatalError("missing \(name)") }
        let center = NSPoint(x: view.bounds.midX, y: view.bounds.midY)
        host.updatePointerTarget(windowPoint: view.convert(center, to: nil))
      }
      // The key bursts followed the selection away from the last row.
      moveList(to: axis.maximum)
      settle()
      until("last row ready for hover") { selectionVisible(199) }
      point("thread-199")
      until("archive action on row 199") { find("archive-199") != nil }
      layout()
      point("archive-199")
      precondition(host.hoveredNode == find("thread-199"), "button lost its parent hover")
      precondition(host.currentCursor == .pointingHand)
      point("thread-198")
      until("move to previous row") { find("archive-198") != nil && find("archive-199") == nil }
      checkAvatarReuse(host) {
        moveList(to: 0)
        precondition(host.hoveredNode == nil)
        settle()
        until("retire hovered row") { find("thread-198") == nil }
      }
      moveList(to: axis.maximum)
      settle()
      until("return to previously hovered row") { find("thread-198") != nil }
      precondition(find("archive-198") == nil, "recycled row kept a hover action")
      moveList(to: axis.maximum - 1)
      if macCoreOffMain && host.rowRecycleAllowed {
        let doc = scroll.flippedDoc
        let rows = doc.subviews.sorted { $0.frame.minY < $1.frame.minY }
        guard let last = rows.last as? SceneBoxView, last.listensHover, last.listensContextMenu,
          last.subviews.contains(where: isMacImageView)
        else { fatalError("missing illustrated hover row") }
        guard deferAppScrollOrder(doc, rows) else {
          fatalError("illustrated mail rows forced a live sort")
        }
      }
      point("thread-199")
      precondition(host.hoveredNode == nil, "moving rows should wait for scroll settlement")
      settle()
      point("thread-199")
      until("second entry") { find("archive-199") != nil }
      host.updatePointerTarget(windowPoint: NSPoint(x: -1, y: -1))
      until("pointer exit") { find("archive-199") == nil }
      point("thread-199")
      until("archive after pointer exit") { find("archive-199") != nil }
      layout()
      let button = host.views[find("archive-199")!]!
      let center = NSPoint(x: button.bounds.midX, y: button.bounds.midY)
      let location = button.convert(center, to: nil)
      host.updatePointerTarget(windowPoint: location)
      let target = host.hitTest(host.superview!.convert(location, from: nil))
      precondition(target === button)
      for kind in [NSEvent.EventType.leftMouseDown, .leftMouseUp] {
        let event = NSEvent.mouseEvent(
          with: kind, location: location, modifierFlags: [],
          timestamp: ProcessInfo.processInfo.systemUptime, windowNumber: window.windowNumber,
          context: nil, eventNumber: 1, clickCount: 1, pressure: 1)!
        if kind == .leftMouseDown {
          button.mouseDown(with: event)
        } else {
          button.mouseUp(with: event)
        }
      }
      until("archive clicked row") { text("done") == "1 done" && find("thread-199") == nil }
      window.becomeKey()
      key("undo_click", "z", 6)
      until("restore clicked row") { text("done") == "0 done" && find("thread-199") != nil }
      print("Checked row hover, nested click, undo and leave across recycling")

      window.resignKey()
      host.updatePointerTarget(windowPoint: NSPoint(x: -1, y: -1))
      func showMenu(_ row: Int) {
        let id = find("thread-\(row)")!
        guard host.triggerContextMenu(for: id, at: .zero) else { fatalError("missing menu \(row)") }
        until("menu for \(row)") { !host.lastContextMenuItems.isEmpty }
        let items = host.lastContextMenuItems
        guard items.map(\.title) == ["Archive \(row)", "Select thread"],
          items[0].enabled == (row != 198), items[1].checked == (row == 198)
        else { fatalError("row \(row) received \(items)") }
      }
      let menus = host.menuHostStorage as! MacMenuHost
      showMenu(198)
      let earlier = menus.activeContextMenu!
      precondition(!earlier.items[0].isEnabled && earlier.items[1].state == .on)
      precondition(host.triggerContextMenu(for: find("avatar-198")!, at: .zero))
      showMenu(199)
      showMenu(199)
      let current = menus.activeContextMenu!
      precondition(current.items[0].isEnabled && current.items[1].state == .off)
      earlier.performActionForItem(at: 1)
      current.performActionForItem(at: 0)
      until("archive from the menu") { find("thread-199") == nil && text("done") == "1 done" }
      expect("checked", "0 selected")
      key("undo_menu", "z", 6)
      until("restore menu row") { text("done") == "0 done" && find("thread-199") != nil }
      print("Checked context menu titles, checkmarks, disabled items and archive target")
      key("select_mode", "s", 1)
      until("selection controls") { find("folder") != nil && find("check-199") != nil }
      expect("batch-info", "later unread 10")
      func rightClick(_ name: String) {
        guard let view = host.views[find(name)!] else { fatalError("missing view \(name)") }
        let point = view.convert(NSPoint(x: view.bounds.midX, y: view.bounds.midY), to: nil)
        let event = NSEvent.mouseEvent(
          with: .rightMouseDown, location: point, modifierFlags: [], timestamp: 0,
          windowNumber: window.windowNumber, context: nil, eventNumber: 2, clickCount: 1,
          pressure: 1)!
        host.rightMouseDown(with: event)
      }
      let plain = host.views[find("batch-menu")!]!
      let plainCenter = NSPoint(x: plain.bounds.midX, y: plain.bounds.midY)
      precondition(plain.hitTest(plain.convert(plainCenter, to: plain.superview)) == nil)
      rightClick("batch-info")
      guard menus.activeContextMenu !== current else { fatalError("missed plain menu target") }
      until("right click on plain menu target") {
        host.lastContextMenuItems.first?.title == "Archive 197"
      }
      rightClick("secondary")
      until("parent context handler") { text("aim-result") == "More 196" }
      precondition(menus.activeContextMenu == nil && host.lastContextMenuItems.isEmpty)
      print("Checked right click on a plain row and a nested button")
      func checkbox(_ index: Int) -> SceneCheckboxView {
        let name = "check-\(index)"
        guard let id = find(name), let box = host.views[id] as? SceneCheckboxView,
          box.nodeId == id, box.button.accessibilityIdentifier() == name
        else { fatalError("missing or stale checkbox \(index)") }
        return box
      }
      let probe = SceneCheckboxView(nodeId: 0, frame: .zero)
      for mixed in [true, false] {
        probe.updateState(false, mixed: mixed)
        precondition(probe.button.state == (mixed ? .mixed : .off))
        probe.button.performClick(nil)
        precondition(probe.button.state == .on)
      }
      var opened: [String] = []
      host.externalLinks.open = { url in
        opened.append(url.absoluteString)
        return true
      }
      func link(_ name: String) -> SceneControlView {
        guard let id = find(name), let view = host.views[id] as? SceneControlView,
          view.nodeId == id, view.accessibilityRole() == .link,
          view.accessibilityIdentifier() == name
        else { fatalError("missing or stale link \(name)") }
        return view
      }
      func mouse(_ view: NSView, _ type: NSEvent.EventType) -> NSEvent {
        let point = view.convert(NSPoint(x: view.bounds.midX, y: view.bounds.midY), to: nil)
        if type == .leftMouseDown {
          guard host.hitTest(host.superview!.convert(point, from: nil)) === view else {
            fatalError("missed link at \(point)")
          }
        }
        return NSEvent.mouseEvent(
          with: type, location: point, modifierFlags: [], timestamp: 0,
          windowNumber: window.windowNumber, context: nil, eventNumber: 3, clickCount: 1,
          pressure: 1)!
      }
      layout()
      let contact = link("contact")
      precondition(contact.accessibilityURL()?.absoluteString == "mailto:team@example.test")
      precondition(contact.accessibilityPerformPress())
      precondition(opened == ["mailto:team@example.test"])
      moveList(to: scroll.mainAxis().maximum)
      settle()
      layout()
      let lastLink = link("open-199")
      precondition(lastLink.accessibilityURL()?.absoluteString == "https://example.test/thread/199")
      lastLink.mouseDown(with: mouse(lastLink, .leftMouseDown))
      lastLink.mouseUp(with: mouse(lastLink, .leftMouseUp))
      precondition(opened.last == "https://example.test/thread/199")
      let last = checkbox(199)
      precondition(last.button.state == .off)
      last.button.performClick(nil)
      precondition(last.button.state == .on, "first click should check the row")
      until("select last thread") { text("checked") == "1 selected" }
      precondition(last.button.state == .on && checkbox(198).button.state == .off)
      showMenu(199)
      let beforeScroll = menus.activeContextMenu!
      moveList(to: 0)
      settle()
      until("top checkboxes") { find("check-0") != nil && find("check-199") == nil }
      beforeScroll.performActionForItem(at: 0)
      let top = checkbox(0)
      precondition(top.button.state == .off)
      top.button.performClick(nil)
      until("select first thread") { text("checked") == "2 selected" }
      expect("done", "0 done")
      top.button.performClick(nil)
      until("deselect first thread") { text("checked") == "1 selected" }
      precondition(top.button.state == .off)
      layout()
      let previousLinks = host.views.values.compactMap { $0 as? SceneLinkTextView }
      let down = link("open-1")
      down.mouseDown(with: mouse(down, .leftMouseDown))
      let previousBoxes = host.views.values.compactMap { $0 as? SceneCheckboxView }
      key("switch_selection", "\t", 48, awaitRow: 50_000)
      until("new selection") { find("check-50000") != nil }
      let newLink = link("open-50001")
      if host.rowRecycleAllowed {
        precondition(previousLinks.contains { $0 === newLink }, "expected link reuse")
      }
      precondition(
        newLink.accessibilityURL()?.absoluteString == "https://example.test/thread/50001")
      down.mouseUp(with: mouse(down, .leftMouseUp))
      precondition(opened.count == 2, "mouse release opened a recycled link")
      let enter = NSEvent.keyEvent(
        with: .keyDown, location: .zero, modifierFlags: [], timestamp: 0,
        windowNumber: window.windowNumber, context: nil, characters: "\r",
        charactersIgnoringModifiers: "\r", isARepeat: false, keyCode: 36)!
      newLink.keyDown(with: enter)
      precondition(opened.count == 3 && opened.last == "https://example.test/thread/50001")
      print("Checked external mail and thread links by accessibility, click and Return after reuse")
      let replacement = checkbox(50_001)
      if host.rowRecycleAllowed {
        precondition(previousBoxes.contains { $0 === replacement }, "expected checkbox reuse")
      }
      precondition(replacement.button.state == .off)
      expect("checked", "0 selected")
      replacement.button.performClick(nil)
      until("select a recycled row") { text("checked") == "1 selected" }
      key("archive_selected", "e", 14)
      until("archive only the recycled thread") {
        find("thread-50000") != nil && find("thread-50001") == nil && text("done") == "1 done"
      }
      let folder = (host.views[find("folder")!] as! SceneSelectView).popup
      precondition(folder.itemTitles == ["Read later", "Reference"], "unexpected folder titles")
      folder.selectItem(at: 1)
      precondition(folder.sendAction(folder.action, to: folder.target))
      until("menu option value") { text("batch-info") == "saved unread 10" }
      let include = (host.views[find("include")!] as! SceneSwitchView).toggle
      include.state = .on
      precondition(include.sendAction(include.action, to: include.target))
      until("switch value") { text("batch-info") == "saved all 10" }
      let slider = (host.views[find("batch")!] as! SceneRangeView).slider
      slider.doubleValue = 24.95.nextUp
      precondition(slider.sendAction(slider.action, to: slider.target))
      until("slider step") { text("batch-info") == "saved all 25" }
      precondition(
        slider.doubleValue == 25 && folder.indexOfSelectedItem == 1 && include.state == .on)
      key("leave_selection", "s", 1)
      until("remove controls") { find("folder") == nil && find("check-50000") == nil }
      precondition(contact.accessibilityURL() == nil && newLink.accessibilityURL() == nil)
      key("return_inbox", "\t", 48, awaitRow: 0)
      until("original inbox") { find("thread-0") != nil && text("checked") == "0 selected" }
      report["archive_first_ms"] = checkMailArchive(host, find) { value, code, expected in
        key("archive_step", value, code, expecting: expected)
      }
      key("tab_rows", "\t", 48, awaitRow: 50_000)
      key("tab_rows", "\t", 48, awaitRow: 0)
      moveList(to: scroll.mainAxis().maximum)
      settle()
      window.becomeKey()
    }

    // Exercise cache invalidation after collecting timing and memory samples.
    let sample = SceneTextView(frame: NSRect(x: 0, y: 0, width: 72.1, height: 24))
    sample.setFrameOrigin(scroll.contentView.documentVisibleRect.origin)
    scroll.flippedDoc.addSubview(sample)
    defer { sample.removeFromSuperview() }
    func bitmap(_ spacing: Float = 0, text: String = "Sample") -> CGImage {
      sample.configure(
        text: text, font: .systemFont(ofSize: 13), lightInk: 0xff00_00ff,
        darkInk: 0x0000_ffff, hasInk: true, alignment: .left, decoration: 0,
        spacing: spacing, lineHeight: nil, clamp: 1, ellipsis: false, whitespace: 0)
      sample.updateLayer()
      return sample.layer!.contents! as! CGImage
    }
    sample.appearance = NSAppearance(named: .aqua)
    let light = bitmap()
    precondition(bitmap() === light)
    sample.appearance = NSAppearance(named: .darkAqua)
    let dark = bitmap()
    precondition(!CFEqual(light.dataProvider!.data!, dark.dataProvider!.data!), "stale ink")
    sample.setFrameSize(NSSize(width: 72.2, height: 24))
    let wider = bitmap()
    precondition(wider !== dark, "fractional size change reused the old layout")
    precondition(bitmap(2) !== wider, "stale letter spacing")
    sample.resetForRecycle()
    precondition(sample.layer!.contents == nil && sample.accessibilityLabel() == "")
    sample.appearance = NSAppearance(named: .aqua)
    sample.setFrameSize(NSSize(width: 72.1, height: 24))
    let restored = bitmap()
    precondition(sample.accessibilityLabel() == "Sample")
    if macCoreOffMain {
      precondition(restored === light)
      // Keep the backing scale and text fixed while the window changes profile.
      let original = window.colorSpace
      func checkProfile(_ profile: NSColorSpace) {
        window.colorSpace = profile
        let image = bitmap()
        precondition(image.colorSpace == profile.cgColorSpace, "stale row color profile")
        precondition(bitmap() === image)
        let expected = packedNSColor(0xff00_00ff).usingColorSpace(profile)!
        let data = image.dataProvider!.data! as Data
        let pixel = stride(from: 0, to: data.count, by: 4).max { data[$0 + 3] < data[$1 + 3] }!
        let alpha = CGFloat(data[pixel + 3])
        precondition(alpha > 200)
        for (index, channel) in [
          expected.blueComponent, expected.greenComponent, expected.redComponent,
        ].enumerated() {
          precondition(abs(CGFloat(data[pixel + index]) - alpha * channel) <= 2, "wrong row ink")
        }
        sample.resetForRecycle()
        sample.appearance = NSAppearance(named: .aqua)
        precondition(bitmap() === image, "missed same-profile row reuse")
      }
      checkProfile(.sRGB)
      checkProfile(.displayP3)
      checkProfile(.sRGB)
      window.colorSpace = original
      // Use small images to reach the entry limit before the pixel budget.
      sample.setFrameSize(NSSize(width: 32, height: 14))
      scroll.rowImages = nil
      let oldest = bitmap(text: "0")
      let second = bitmap(text: "1")
      for n in 2...128 { _ = bitmap(text: String(n)) }
      precondition(bitmap(text: "1") === second)
      precondition(bitmap(text: "0") !== oldest)
      // One-off subjects must not displace a frequently drawn sender.
      let sender = bitmap(text: "Sender")
      for n in 0..<384 {
        _ = bitmap(text: "Subject \(n)")
        if n % 5 == 4 {
          precondition(bitmap(text: "Sender") === sender, "redrew a recurring sender")
        }
      }
      // A label that stops recurring must lose its second chance.
      for n in 0..<256 { _ = bitmap(text: "New \(n)") }
      precondition(bitmap(text: "Sender") !== sender, "held a stale sender indefinitely")
      // Hit every slot, then force a replacement with no cold slot left.
      scroll.rowImages = nil
      let full = (0..<128).map { bitmap(text: "Full \($0)") }
      for n in full.indices { precondition(bitmap(text: "Full \(n)") === full[n]) }
      _ = bitmap(text: "Another")
      precondition(bitmap(text: "Full 1") === full[1])
      precondition(bitmap(text: "Full 0") !== full[0])
      func checkBypass(_ text: String) {
        let image = bitmap(text: text)
        _ = bitmap(text: "other")
        precondition(bitmap(text: text) !== image)
      }
      let preview = String(repeating: "é", count: 32)
      let saved = bitmap(text: preview)
      _ = bitmap(text: "other")
      precondition(bitmap(text: preview) === saved)
      checkBypass(preview + "a")
      sample.setFrameSize(NSSize(width: 750, height: 32))
      let compact = bitmap(text: "Status #42")
      let fullWidth = Int(ceil(sample.bounds.width * sample.layer!.contentsScale))
      precondition(compact.width < fullWidth / 2, "short label allocated a full row")
      precondition(bitmap(text: "Status ✓").width == fullWidth)
      sample.setFrameSize(NSSize(width: 750, height: 320))
      checkBypass("oversized label")
    }
    if macCoreOffMain {
      let probe = SceneScrollView(nodeId: list, frame: scroll.frame)
      probe.host = host
      let doc = probe.flippedDoc
      let top = SceneBoxView(nodeId: 1, frame: NSRect(x: 0, y: 0, width: 100, height: 30))
      let bottom = SceneBoxView(nodeId: 2, frame: NSRect(x: 0, y: 30, width: 100, height: 30))
      let caption = SceneTextView(frame: top.bounds)
      top.addSubview(caption)
      doc.addSubview(bottom)
      doc.addSubview(top)
      let rows = [top, bottom]
      precondition(!deferAppScrollOrder(doc, rows))
      probe.isLiveScrolling = true
      top.isPressable = true
      precondition(!deferAppScrollOrder(doc, rows))
      top.isPressable = false
      bottom.setFrameOrigin(NSPoint(x: 0, y: 29))
      precondition(!deferAppScrollOrder(doc, rows))
      bottom.setFrameOrigin(NSPoint(x: 0, y: 30))
      caption.setFrameOrigin(NSPoint(x: 0, y: 1))
      precondition(!deferAppScrollOrder(doc, rows))
      caption.setFrameOrigin(.zero)
      if host.rowRecycleAllowed {
        let avatar = SceneImageView(nodeId: 3, frame: NSRect(x: 1, y: 2, width: 24, height: 24))
        top.addSubview(avatar)
        top.listensHover = true
        top.listensContextMenu = true
        avatar.layer?.masksToBounds = true
        top.hitSlop.bottom = 1
        precondition(!deferAppScrollOrder(doc, rows))
        top.hitSlop.bottom = 0
        avatar.setFrameOrigin(NSPoint(x: 1, y: 7))
        precondition(!deferAppScrollOrder(doc, rows))
        avatar.setFrameOrigin(NSPoint(x: 1, y: 2))
        avatar.layer?.masksToBounds = false
        precondition(!deferAppScrollOrder(doc, rows))
        avatar.layer?.masksToBounds = true
        avatar.imageEdges = 1
        avatar.layer?.masksToBounds = true
        precondition(!deferAppScrollOrder(doc, rows))
        avatar.imageEdges = 0
        avatar.layer?.masksToBounds = true
        let action = SceneControlView(nodeId: 4, frame: top.bounds)
        top.addSubview(action)
        precondition(!deferAppScrollOrder(doc, rows))
        action.removeFromSuperview()
        doc.setFrameSize(NSSize(width: 100, height: 60))
        bottom.listensHover = true
        precondition(deferAppScrollOrder(doc, rows) && doc.subviews.first === bottom)
        for (y, expected) in [(29.5, top), (30.0, bottom)] {
          let point = doc.convert(NSPoint(x: 16, y: y), to: doc.superview)
          guard doc.hitTest(point) === expected else { fatalError("wrong row at \(y)") }
        }
        _ = doc.accessibilityChildren()
        precondition(doc.subviews.first === top)
        bottom.setFrameOrigin(.zero)
        top.setFrameOrigin(NSPoint(x: 0, y: 30))
        precondition(deferAppScrollOrder(doc, [bottom, top]))
        probe.isLiveScrolling = false
        precondition(doc.subviews.first === bottom)
      }

      // Pin the quiet interval in viewports from the end, independent of worker timing.
      let end = scroll.mainAxis().maximum
      let port = scroll.contentView.bounds.height
      moveList(to: end)
      host.enqueueMacScroll(scroll, allowQuiet: false, interactive: false)
      host.flushMacScrollReports()
      let before = host.scrollReports.postedCount
      func back(_ fraction: Double, within quiet: ClosedRange<Double> = 0...0.35) {
        host.scrollReports.quiet[list] = (
          host.snapshot!.header.revision, scroll.bounds.size,
          end - quiet.upperBound * port, end - quiet.lowerBound * port
        )
        scroll.contentView.scroll(to: NSPoint(x: 0, y: end - fraction * port))
        host.enqueueMacScroll(scroll, allowQuiet: true, interactive: true)
      }
      for step in [0.08, 0.16, 0.24, 0.32, 0.16, 0.0, 0.17] {
        back(step, within: 0...0.42)
        host.flushMacScrollReports()
      }
      precondition(host.scrollReports.postedCount == before, "ordinary travel should stay quiet")
      back(0.34)
      precondition(host.scrollReports.pending[list]?.offset == scroll.mainAxis().offset)
      // A reversal in the same run-loop turn must replace the queued offset.
      back(0.18)
      precondition(host.scrollReports.pending[list]?.offset == scroll.mainAxis().offset)
      host.flushMacScrollReports()
      precondition(host.scrollReports.postedCount == before + 1)

      // A jump widens the quiet interval. Four small steps should trigger a
      // report before a fifth would look like another jump in either direction.
      back(0.70)
      host.flushMacScrollReports()
      for direction in [1.0, -1.0] {
        let start = direction > 0 ? 0.70 : 1.10
        let quiet = direction > 0 ? 0.35...1.55 : 0.25...1.45
        for step in 1...3 {
          back(start + direction * Double(step) * 0.10, within: quiet)
          precondition(host.scrollReports.pending[list] == nil)
        }
        back(start + direction * 0.40, within: quiet)
        guard host.scrollReports.pending[list]?.offset == scroll.mainAxis().offset else {
          fatalError("expected an early refill inside the widened quiet interval")
        }
        host.flushMacScrollReports()
      }
      // A projected exit below the jump threshold only needs a head start
      // when there are no rows behind the moving clip to recycle.
      for (origin, direction) in [(end, -1.0), (0.0, 1.0), (end / 2, 1.0)] {
        moveList(to: origin)
        host.enqueueMacScroll(scroll, allowQuiet: false, interactive: false)
        host.flushMacScrollReports()
        let low = origin == 0 ? 0 : origin - 0.36 * port
        let high = origin == end ? end : origin + 0.36 * port
        for tick in 1...4 {
          host.scrollReports.quiet[list] = (
            host.snapshot!.header.revision, scroll.bounds.size, low, high
          )
          let y = origin + direction * Double(tick) * 0.08 * port
          scroll.contentView.scroll(to: NSPoint(x: 0, y: y))
          host.enqueueMacScroll(scroll, allowQuiet: true, interactive: true)
          let queued = host.scrollReports.pending[list]?.offset
          if tick == 4 && (origin == end || origin == 0) {
            guard queued == scroll.mainAxis().offset else { fatalError("late edge refill at \(y)") }
          } else {
            precondition(queued == nil, "premature refill")
          }
        }
        host.flushMacScrollReports()
      }
      moveList(to: end - 0.70 * port)
      host.enqueueMacScroll(scroll, allowQuiet: false, interactive: false)
      host.flushMacScrollReports()
      // Nothing needs refilling when the quiet interval reaches the end.
      back(0.30, within: 0...1.05)
      precondition(host.scrollReports.pending[list] == nil)
      settle()
    }
    // Exercise actual traversal after the non-Tab work counters have been read.
    key("compose", "c", 8)
    guard let to = host.views[find("to")!] as? NSTokenField,
      let cc = host.views[find("cc")!] as? NSTokenField, window.makeFirstResponder(to),
      let editor = to.currentEditor() as? NSTextView
    else { fatalError("missing recipient editors on reopen") }
    precondition(editor.string.isEmpty, "a previous draft survived reset")
    for address in ["one@example.test", "two@example.test"] {
      editor.insertText(address, replacementRange: editor.selectedRange())
      editor.insertNewline(nil)
    }
    until("address order") { text("to-value") == "one@example.test, two@example.test" }
    var order = "one@example.test, two@example.test"
    // A headless host may have no pasteboard server. Use a private board for this transfer.
    let board = NSPasteboard.withUniqueName()
    defer { board.releaseGlobally() }
    let canTransfer = board.clearContents() > 0
    report["recipient_transfer"] = canTransfer
    if canTransfer {
      editor.setSelectedRange(NSRange(location: 0, length: 1))
      precondition(editor.writeSelection(to: board, types: editor.writablePasteboardTypes))
      precondition(board.string(forType: .string) == "one@example.test")
      editor.deleteBackward(nil)
      editor.setSelectedRange(NSRange(location: 1, length: 0))
      precondition(editor.readSelection(from: board))
      order = "two@example.test, one@example.test"
      until("move selected address to end") { text("to-value") == order }
      precondition(editor.string == "\u{fffc}\u{fffc}")
    }
    editor.setSelectedRange(NSRange(location: 2, length: 0))
    editor.insertText("three@example.test", replacementRange: editor.selectedRange())
    let tab = NSEvent.keyEvent(
      with: .keyDown, location: .zero, modifierFlags: [],
      timestamp: ProcessInfo.processInfo.systemUptime, windowNumber: window.windowNumber,
      context: nil, characters: "\t", charactersIgnoringModifiers: "\t", isARepeat: false,
      keyCode: 48)!
    editor.keyDown(with: tab)
    until("Tab commit") { text("to-value") == order + ", three@example.test" }
    guard let next = cc.currentEditor(), window.firstResponder === next else {
      fatalError("Tab missed Cc")
    }
    precondition((to.objectValue as? [String])?.count == 3, "Tab lost the pending address")
    let back = NSEvent.keyEvent(
      with: .keyDown, location: .zero, modifierFlags: .shift,
      timestamp: ProcessInfo.processInfo.systemUptime, windowNumber: window.windowNumber,
      context: nil, characters: "\u{19}", charactersIgnoringModifiers: "\u{19}",
      isARepeat: false, keyCode: 48)!
    next.keyDown(with: back)
    guard let previous = to.currentEditor(), window.firstResponder === previous else {
      fatalError("Shift-Tab missed To")
    }
    try! JSONSerialization.data(withJSONObject: report, options: [.prettyPrinted, .sortedKeys])
      .write(
        to: URL(fileURLWithPath: "report.json"))
  }

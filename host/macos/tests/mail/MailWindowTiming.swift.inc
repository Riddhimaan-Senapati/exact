extension ExactMacAppDelegate {
  @MainActor func exerciseWindow() {
    let visible = !ProcessInfo.processInfo.arguments.contains("--exact-background")
    precondition((Bundle.main.infoDictionary?["LSBackgroundOnly"] as? Bool ?? false) == !visible)
    precondition(!visible || !NSScreen.screens.isEmpty)
    applicationDidFinishLaunching(Notification(name: NSApplication.didFinishLaunchingNotification))
    guard let window, let host = sessionView else { preconditionFailure("missing window") }
    // Boot must keep the same worker and its outstanding mount request.
    guard let opening = host.callsStorage else { preconditionFailure("missing worker") }
    precondition(startMacCalls(host, planData) && host.callsStorage === opening)
    func find(_ name: String) -> UInt32? { host.testIds.first { $0.value == name }?.key }
    func text(_ name: String) -> String {
      guard let id = find(name) else { return "" }
      return host.snapshot?.text(id) ?? ""
    }
    var materials = MailMaterials()
    func expect(_ name: String, _ value: String) {
      if text(name) != value {
        fatalError("\(name) expected \(value), got \(text(name))")
      }
    }
    func until(_ label: String, _ ready: () -> Bool) {
      let timeout = Date().addingTimeInterval(30)
      while !ready() {
        if Date() > timeout {
          fatalError(
            "timed out waiting for \(label) at \(text("cursor")), \(text("count")), \(text("mode"))"
          )
        }
        _ = RunLoop.main.run(mode: .default, before: Date().addingTimeInterval(0.01))
      }
    }
    func layout() {
      window.layoutIfNeeded()
      if visible { window.displayIfNeeded() }
    }
    layout()
    until("first rows") {
      text("cursor") == "Thread 0" && text("count") == "200 loaded" && find("thread-0") != nil
    }
    layout()
    let processStart = exact_process_start()
    precondition(processStart > 0)
    func launchMilliseconds() -> Double {
      (CFAbsoluteTimeGetCurrent() + kCFAbsoluteTimeIntervalSince1970 - processStart) * 1000
    }
    let launch = launchMilliseconds()
    if !visible { materials.checkHelp(host, find, open: false, deferred: true) }
    let rows = host.testIds.values.filter { $0.hasPrefix("thread-") }.count
    precondition((1..<200).contains(rows), "expected a virtualized window, got \(rows)")
    let list = find("rows")!
    let scroll = host.views[list] as! SceneScrollView
    let first = host.snapshot!.node(find("thread-0")!)!
    precondition(first.height == 36)
    let required = Int(ceil(scroll.contentSize.height / CGFloat(first.height)))
    let coversViewport = (0..<required).allSatisfy { find("thread-\($0)") != nil }
    if !visible { window.becomeKey() }
    precondition(window.makeFirstResponder(host))

    let observeEdit = ProcessInfo.processInfo.environment["EXACT_MAIL_EDIT_TURN"] == "1"
    var firstPaletteEditTurn: [String: Double] = [:]
    var cursor = 0
    var richTransfer = false
    var samples = [String: [Double]]()
    var counts = [String: [String: Int]]()
    func measure(
      _ label: String, awaitRow: Int? = nil, expecting: (String, String)? = nil,
      _ action: () -> Void
    ) {
      var labels = [label]
      if label == "escape" {
        labels.append("escape_" + text("mode"))
      } else if label == "palette" || label == "palette_focus" {
        labels.append((samples[label] == nil ? "first_" : "warm_") + label)
      }
      let previous = host.snapshot!.header.revision
      let created = host.createdViewCount
      let recycled = host.recycledViewCount
      let loops = host.keyLoopRebuildCount
      let postsBefore = host.scrollReports.postedCount
      let start = DispatchTime.now().uptimeNanoseconds
      action()
      let dispatched = DispatchTime.now().uptimeNanoseconds
      if let row = awaitRow {
        until("\(label) row \(row)") {
          text("cursor") == "Thread \(row)" && text("count") == "200 loaded"
            && selectionVisible(row)
        }
      }
      let isScroll = ["scroll", "flick", "sweep"].contains(label)
      if macCoreOffMain && !isScroll && label != "f13" && !label.hasSuffix("_focus") {
        until(label) {
          // A pending focus or selection change can publish first.
          guard host.snapshot?.header.revision != previous else { return false }
          if let (field, value) = expecting { return text(field) == value }
          switch label {
          case "first_j", "j": return text("cursor") == "Thread 1"
          case "first_k", "k": return text("cursor") == "Thread 0"
          case "repeat_j_30ms", "repeat_j_60hz":
            // The worker acknowledges the clip movement after the cursor label arrives.
            return text("cursor") == "Thread \(cursor + 1)" && selectionVisible(cursor + 1)
          case "escape": return text("mode") == "list"
          case "palette", "search", "compose": return text("mode") == label
          case "palette_insert", "search_insert": return text("filter-value") == "i"
          case "compose_insert": return text("body-value") == "a"
          case "enter": return text("mode") == "conversation"
          default: return true
          }
        }
      }
      layout()
      let elapsed = Double(DispatchTime.now().uptimeNanoseconds - start) / 1_000_000
      if isScroll {
        labels.append(
          label + (host.scrollReports.postedCount == postsBefore ? "_quiet" : "_posted"))
      } else {
        samples[label + "_dispatch", default: []].append(Double(dispatched - start) / 1e6)
      }
      let changed = host.snapshot!.header.revision != previous
      for label in labels {
        samples[label, default: []].append(elapsed)
        counts[label, default: [:]]["published", default: 0] += changed ? 1 : 0
        counts[label]!["created", default: 0] += host.createdViewCount - created
        counts[label]!["recycled", default: 0] += host.recycledViewCount - recycled
        counts[label]!["key_loops", default: 0] += host.keyLoopRebuildCount - loops
        counts[label]!["last_placements", default: 0] += changed ? host.lastApplyPlacementCount : 0
      }
    }
    func selectionVisible(_ index: Int) -> Bool {
      guard let id = find("thread-\(index)"), let row = host.views[id] else { return false }
      let frame = scroll.flippedDoc.convert(row.bounds, from: row)
      let clip = scroll.contentView.documentVisibleRect
      let room = min(72, max(0, (clip.height - frame.height) / 2))
      let top = max(0, frame.minY - room)
      let bottom = min(scroll.flippedDoc.bounds.height, frame.maxY + room)
      return frame.height == 36 && top >= clip.minY && bottom <= clip.maxY
    }
    func keyEvent(_ value: String, _ code: UInt16, command: Bool = false, repeated: Bool = false)
      -> NSEvent
    {
      NSEvent.keyEvent(
        with: .keyDown, location: .zero, modifierFlags: command ? .command : [],
        timestamp: ProcessInfo.processInfo.systemUptime, windowNumber: window.windowNumber,
        context: nil, characters: value, charactersIgnoringModifiers: value, isARepeat: repeated,
        keyCode: code)!
    }
    func key(
      _ label: String, _ value: String, _ code: UInt16, command: Bool = false,
      repeated: Bool = false, awaitRow: Int? = nil, expecting: (String, String)? = nil
    ) {
      let event = keyEvent(value, code, command: command, repeated: repeated)
      measure(label, awaitRow: awaitRow, expecting: expecting) {
        if command {
          precondition(host.performKeyEquivalent(with: event), "shortcut not delivered")
        } else {
          host.keyDown(with: event)
        }
      }
      if let (field, value) = expecting { expect(field, value) }
      // A changed cursor alone cannot prove that recycled views show the new mailbox.
      if label == "tab_rows" || label == "first_tab", let first = awaitRow {
        for index in first..<(first + required) {
          let children = host.snapshot!.children(find("thread-\(index)")!)
          let avatar = host.views[children[1]] as! SceneImageView
          let sender = host.views[children[2]] as! SceneTextView
          precondition(avatar.accessibilityLabel() == sender.accessibilityLabel())
          precondition(avatar.nodeId == find("avatar-\(index)"))
          precondition(avatar.layer?.sublayers?.first?.contents != nil)
          let subject = host.views[children[3]] as! SceneTextView
          precondition(subject.accessibilityLabel()?.hasSuffix(" #\(index)") == true)
        }
      }
    }
    func escape() {
      precondition(window.makeFirstResponder(host))
      key("escape", "\u{1b}", 53)
      expect("mode", "list")
    }
    key("first_j", "j", 38, awaitRow: 1)
    let usable = launchMilliseconds()
    until("40 by 20 natural image and first sender bitmap") {
      guard let id = find("natural"), let natural = host.snapshot?.node(id),
        let avatar = find("avatar-0"), let view = host.views[avatar] as? SceneImageView
      else { return false }
      return natural.width == 40 && natural.height == 20 && view.bounds.width == 24
        && view.layer?.sublayers?.first?.contents != nil && !macImagesPending(host)
    }
    expect("cursor", "Thread 1")
    precondition(selectionVisible(1))
    let ready = launchMilliseconds()
    key("first_k", "k", 40)
    expect("cursor", "Thread 0")
    // Let AppKit finish menu setup and one-time service lookups between cold and steady runs.
    let menuStart = ProcessInfo.processInfo.systemUptime
    RunLoop.main.run(until: Date().addingTimeInterval(0.2))
    let settleTime = (ProcessInfo.processInfo.systemUptime - menuStart) * 1000
    if !visible {
      until("idle field editor") { window.fieldEditor(false, for: nil) != nil }
      materials.checkHelp(host, find, open: false)
    }
    checkMailLabels(host, find, selected: false)
    let checkHeader = mailHeader(host)
    // Switch before any row edits can warm another image size.
    key("first_tab", "\t", 48, awaitRow: 50_000)
    checkHeader()
    key("first_tab", "\t", 48, awaitRow: 0)
    for cycle in 0..<24 {
      key("x", "x", 7, expecting: ("checked", "1 selected"))
      if cycle == 0 { checkMailLabels(host, find, selected: true) }
      key("j", "j", 38)
      expect("cursor", "Thread 1")
      if cycle == 0 { checkHeader() }
      key("x", "x", 7, expecting: ("checked", "2 selected"))
      key("e", "e", 14, expecting: ("done", "2 done"))
      expect("count", "198 loaded")
      expect("cursor", "Thread 3")
      key("z", "z", 6, expecting: ("done", "0 done"))
      expect("count", "200 loaded")
      expect("cursor", "Thread 1")
      key("x", "x", 7, expecting: ("checked", "1 selected"))
      key("k", "k", 40)
      expect("cursor", "Thread 0")
      key("x", "x", 7, expecting: ("checked", "0 selected"))
      key("f13", "\u{f710}", 105)
      expect("cursor", "Thread 0")
      key("tab_rows", "\t", 48, awaitRow: 50_000)
      key("tab_rows", "\t", 48, awaitRow: 0)
      key("enter", "\r", 36)
      expect("mode", "conversation")
      if cycle == 0 { checkHeader() }
      precondition(!text("subject").isEmpty)
      escape()
      for mode in ["palette", "search"] {
        let firstEdit = observeEdit && mode == "palette" && firstPaletteEditTurn.isEmpty
        let startOfEdit = firstEdit ? DispatchTime.now().uptimeNanoseconds : 0
        let startCPU = firstEdit ? clock() : 0
        if mode == "palette" {
          key(mode, "k", 40, command: true)
        } else {
          key(mode, "/", 44)
        }
        expect("mode", mode)
        let field = host.views[find("query")!] as! SceneTextField
        func editingFilter() -> Bool {
          guard let editor = field.currentEditor() else { return false }
          return window.firstResponder === editor
        }
        measure(mode + "_focus") { until(mode + " editor focus", editingFilter) }
        let editor = field.currentEditor() as! NSTextView
        measure(mode + "_insert") {
          editor.insertText("i", replacementRange: NSRange(location: 0, length: 0))
        }
        if firstEdit {
          // Stop the timer at the first idle boundary. Measure synchronous dispatch,
          // focus, insertion and any queued work that runs before AppKit waits.
          let observer = CFRunLoopObserverCreateWithHandler(
            nil, CFRunLoopActivity.beforeWaiting.rawValue, false, CFIndex.max
          ) { _, _ in
            firstPaletteEditTurn = [
              "wall_ms": Double(DispatchTime.now().uptimeNanoseconds - startOfEdit) / 1e6,
              "cpu_ms": Double(clock() - startCPU) * 1e3 / Double(CLOCKS_PER_SEC),
            ]
          }
          CFRunLoopAddObserver(CFRunLoopGetMain(), observer, .commonModes)
          until("first edit run-loop turn") { !firstPaletteEditTurn.isEmpty }
        }
        expect("filter-value", "i")
        if mode == "search" && cycle == 0 {
          precondition(host.performAccessiblePress(find("leave")!))
          until("command-only blur and dark scheme") {
            window.firstResponder === host && window.appearance?.name == .darkAqua
          }
          precondition(host.performAccessiblePress(find("resume")!))
          until("command-only focus and system scheme") {
            editingFilter() && window.appearance == nil
          }
          expect("filter-value", "i")
        }
        if mode == "search" { precondition(text("count") != "200 loaded") }
        if cycle < 2 {
          materials.check(mode, cycle, host, find)
        }
        escape()
        if cycle < 2 {
          materials.dismissed(host, find)
        }
      }
      key("compose", "c", 8)
      expect("mode", "compose")
      if cycle == 0 { checkHeader() }
      let editor = (host.views[find("body")!] as! SceneTextAreaScroll).textArea
      if cycle == 0 {
        guard let to = host.views[find("to")!] as? NSTokenField,
          window.makeFirstResponder(to), let draft = to.currentEditor() as? NSTextView
        else { fatalError("multiple email did not install a token editor") }
        func enter(_ value: String) {
          draft.insertText(value, replacementRange: draft.selectedRange())
        }
        func tokenCount() -> Int {
          var count = 0
          let content = draft.attributedString()
          content.enumerateAttribute(.attachment, in: NSRange(location: 0, length: content.length))
          {
            value, _, _ in if value is NSTextAttachment { count += 1 }
          }
          return count
        }
        enter("editor@example.test")
        until("draft echo") { text("to-value") == "editor@example.test" }
        precondition(tokenCount() == 0, "an input echo committed an unfinished recipient")
        enter(",")
        enter("news@example.test")
        enter(";")
        until("two recipients") { text("to-value") == "editor@example.test, news@example.test" }
        precondition(tokenCount() == 2, "delimiters lost an address token")
        draft.setSelectedRange(NSRange(location: 0, length: 1))
        draft.deleteBackward(nil)
        until("remove one token") { text("to-value") == "news@example.test" }
        precondition(tokenCount() == 1 && window.firstResponder === draft)
        func completions(_ prefix: String) -> [String] {
          to.delegate?.tokenField?(
            to, completionsForSubstring: prefix, indexOfToken: 1,
            indexOfSelectedItem: nil) as? [String] ?? []
        }
        precondition(completions("ED") == ["editor@example.test"], "missing recent address")
        precondition(completions("news").isEmpty, "suggested an existing recipient")
        enter("press@example.test")
        draft.insertNewline(nil)
        until("replacement") { text("to-value") == "press@example.test, news@example.test" }
        precondition(tokenCount() == 2, "Return did not commit the replacement")
        draft.setSelectedRange(NSRange(location: 2, length: 0))
        enter("other@example.test")
        precondition(window.makeFirstResponder(editor))
        until("commit on blur") {
          text("to-value") == "press@example.test, news@example.test, other@example.test"
        }
        guard window.makeFirstResponder(to), let reentered = to.currentEditor() as? NSTextView
        else {
          fatalError("could not refocus recipients")
        }
        precondition(reentered.string == String(repeating: "\u{fffc}", count: 3))
        // Replacing a selected attachment must keep the neighboring addresses and their order.
        reentered.setSelectedRange(NSRange(location: 1, length: 1))
        reentered.insertText("list@example.test", replacementRange: reentered.selectedRange())
        reentered.insertNewline(nil)
        until("edit middle address") {
          text("to-value") == "press@example.test, list@example.test, other@example.test"
        }
        reentered.setSelectedRange(NSRange(location: 3, length: 0))
        reentered.deleteBackward(nil)
        until("backspace a whole address") {
          text("to-value") == "press@example.test, list@example.test"
        }
        guard let cc = host.views[find("cc")!] as? NSTokenField,
          window.makeFirstResponder(cc), let copy = cc.currentEditor() as? NSTextView
        else { fatalError("missing copy field") }
        let suggestions = cc.delegate?.tokenField?(
          cc, completionsForSubstring: "ed", indexOfToken: 0, indexOfSelectedItem: nil)
        precondition(suggestions == nil, "autocomplete off offered another field's history")
        copy.insertText("copy@example.test", replacementRange: copy.selectedRange())
        copy.insertNewline(nil)
        precondition(window.makeFirstResponder(to))
        until("commit change-only copy") { text("cc-value") == "copy@example.test" }
        precondition(completions("copy").isEmpty, "autocomplete off recorded an address")
      }
      precondition(window.makeFirstResponder(editor))
      measure("compose_insert") {
        editor.insertText("a", replacementRange: NSRange(location: 0, length: 0))
      }
      expect("body-value", "a")
      if cycle == 0 {
        let italic = keyEvent("i", 34, command: true)
        let link = keyEvent("k", 40, command: true)
        editor.setMarkedText(
          "あ", selectedRange: NSRange(location: 1, length: 0),
          replacementRange: editor.selectedRange())
        precondition(editor.hasMarkedText() && !editor.performKeyEquivalent(with: italic))
        precondition(!dispatchAppMenuKeyEquivalent(host, link))
        precondition(!editor.performKeyEquivalent(with: link) && editor.hasMarkedText())
        expect("body-value", "a")
        editor.insertText("海🌊", replacementRange: editor.markedRange())
        until("committed composition") { text("body-value") == "a海🌊" }
        let selection = NSRange(location: 1, length: 3)
        editor.setSelectedRange(selection)
        if !visible {
          func sendColor(_ active: Bool) -> Bool {
            guard let id = find("send"), let box = host.views[id] as? SceneBoxView,
              let layer = box.layer, let paint = box.paint
            else { return false }
            let expected: UInt32 = active ? 0x1F6F_EBFF : 0x6768_6AFF
            let actual = macViewIsDark(box) ? paint.background_dark : paint.background_light
            guard actual == expected else { return false }
            // An offscreen window has no display pass to flush the pending AppKit repaint.
            box.displayIfNeeded()
            let layers = [layer] + (layer.sublayers ?? [])
            guard layers.contains(where: { $0.backgroundColor == packedNSColor(expected).cgColor })
            else {
              fatalError(
                "Paint \(String(expected, radix: 16)) missing from \(layers.map { String(describing: $0.backgroundColor) })"
              )
            }
            return true
          }
          until("key Send color") { sendColor(true) }
          window.resignKey()
          until("inactive Send color") { sendColor(false) }
          precondition(window.firstResponder === editor && editor.selectedRange() == selection)
          window.becomeKey()
          until("restored Send color") { sendColor(true) }
          precondition(window.firstResponder === editor && editor.selectedRange() == selection)
          expect("body-value", "a海🌊")
          print("Send followed key changes without losing the selection")
        }
        func checkPaletteKey(_ available: Bool) {
          guard
            let item = NSApp.mainMenu?.items.compactMap(\.submenu).flatMap(\.items)
              .first(where: { $0.title == "Commands" }),
            item.keyEquivalent == (available ? "k" : ""), item.isEnabled
          else { fatalError("palette key availability should be \(available)") }
        }
        checkPaletteKey(false)
        // The worker can echo the edit before AppKit closes the event's undo group.
        until("composition undo group") { editor.editorUndo.groupingLevel == 0 }
        guard host.performKeyEquivalent(with: link), editor.string == "a[海🌊]()",
          editor.selectedRange() == NSRange(location: 7, length: 0)
        else { fatalError("the app took the composer link shortcut: \(editor.string)") }
        until("link syntax") { text("body-value") == "a[海🌊]()" }
        expect("mode", "compose")
        editor.undo(nil)
        until("undo link") { text("body-value") == "a海🌊" }
        editor.setSelectedRange(selection)
        precondition(host.performKeyEquivalent(with: link))
        editor.insertText("https://example.test", replacementRange: editor.selectedRange())
        until("link destination") { text("body-value") == "a[海🌊](https://example.test)" }
        editor.setSelectedRange(NSRange(location: 2, length: 0))
        precondition(host.performKeyEquivalent(with: link))
        until("remove link") { text("body-value") == "a海🌊" }
        until("link removal undo group") { editor.editorUndo.groupingLevel == 0 }
        editor.setSelectedRange(selection)
        precondition(host.performKeyEquivalent(with: italic), "italic not routed to composer")
        let source = editor.string
        precondition(source == "a*海🌊*", "italic changed the wrong UTF-16 range")
        until("formatted source") { text("body-value") == source }
        func isItalic() -> Bool {
          let font = editor.textStorage!.attribute(.font, at: 2, effectiveRange: nil) as! NSFont
          return NSFontManager.shared.traits(of: font).contains(.italicFontMask)
        }
        until("styled text") { isItalic() }
        let selected = editor.selectedRange()
        precondition(host.performAccessiblePress(find("format")!))
        until("plain text") { editor.formatting == nil && !isItalic() }
        precondition(window.firstResponder === editor)
        checkPaletteKey(true)
        precondition(!editor.readablePasteboardTypes.contains(MacMarkdownPaste.markdown))
        precondition(editor.selectedRange() == selected && editor.string == source)
        precondition(host.performAccessiblePress(find("format")!))
        until("restyled text") { isItalic() }
        checkPaletteKey(false)
        print("Composer took and released the palette shortcut without moving focus")
        precondition(editor.selectedRange() == selected && editor.string == source)
        precondition(window.makeFirstResponder(editor))
        editor.undo(nil)
        until("undo markup") { text("body-value") == "a海🌊" }
        @MainActor func checkHTML(_ fragment: String, _ expected: String?) {
          let result = MacMarkdownPaste.decode(Data(fragment.utf8), type: .html)
          guard result == expected else { fatalError("HTML produced \(result ?? "nil")") }
        }
        checkHTML(
          #"<h2>Inbox</h2><ol start="7"><li><span style="font-weight: 700">Read</span></li><li><s>Done</s></li></ol>"#,
          "## Inbox\n\n7. **Read**\n8. ~~Done~~")
        checkHTML(
          #"<script>ignored</script><p style="display:none">ignored</p><a href="file:///ignored">Name</a><img src="https://example.test/pic" alt="🍊">"#,
          "Name🍊")
        checkHTML(
          #"<a href="https://example.test/a(b)">[Look]</a> <code>a`b</code>"#,
          #"[\[Look\]](https://example.test/a%28b%29) ``a`b``"#)
        checkHTML("<div><img src='https://example.test/pic'></div>", nil)
        checkHTML(String(repeating: "<div>", count: 65) + "deep", nil)
        precondition(MacMarkdownPaste.decode(Data("plain".utf8), type: .rtf) == nil)
        let types = editor.readablePasteboardTypes
        guard let html = types.firstIndex(of: .html), let rtf = types.firstIndex(of: .rtf),
          let plain = types.firstIndex(of: .string), html < plain, rtf < plain
        else { fatalError("formatted clipboard text is lost to the plain alternative") }
        let pasteboard = NSPasteboard.withUniqueName()
        defer { pasteboard.releaseGlobally() }
        if pasteboard.clearContents() > 0 {
          let html = """
            <p>Meet <strong>海🌊</strong> &amp; <em>review</em><br><a href="https://example.test/a">Plan</a></p>
            <table><tr><th>Time</th><th>Place</th></tr><tr><td>9</td><td>Bay</td></tr></table>
            <ul><li>Bring<ul><li>Map</li></ul></li></ul>
            """
          precondition(pasteboard.setString("plain alternative", forType: .string))
          precondition(pasteboard.setString(html, forType: .html))
          editor.setSelectedRange(NSRange(location: 1, length: 3))
          precondition(editor.readSelection(from: pasteboard))
          let expected =
            "aMeet **海🌊** & *review*\n[Plan](https://example.test/a)"
            + "\n\n| Time | Place |\n| --- | --- |\n| 9 | Bay |\n\n- Bring\n  - Map"
          guard editor.string == expected else {
            fatalError("rich paste produced \(editor.string)")
          }
          until("HTML paste") { text("body-value") == expected }
          editor.undo(nil)
          until("undo HTML paste") { text("body-value") == "a海🌊" }
          editor.redo(nil)
          until("redo HTML paste") { text("body-value") == expected }
          editor.undo(nil)
          until("restore draft") { text("body-value") == "a海🌊" }
          let source = "# Friday 🌊\n**Plan** with [link](https://example.test)\n"
          pasteboard.clearContents()
          let rtf = Data(#"{\rtf1\ansi Meet \b here\b0  right \i now\i0 .}"#.utf8)
          precondition(pasteboard.setData(rtf, forType: .rtf))
          precondition(pasteboard.setString("plain alternative", forType: .string))
          editor.selectAll(nil)
          precondition(editor.readSelection(from: pasteboard))
          until("RTF paste") { text("body-value") == "Meet **here** right *now*." }
          editor.selectAll(nil)
          precondition(editor.readSelection(from: pasteboard, type: .string))
          until("paste as plain text") { text("body-value") == "plain alternative" }
          pasteboard.clearContents()
          precondition(pasteboard.setString("<script>ignored</script>", forType: .html))
          precondition(pasteboard.setString("readable fallback", forType: .string))
          editor.selectAll(nil)
          precondition(editor.readSelection(from: pasteboard))
          until("empty rich fragment") { text("body-value") == "readable fallback" }
          editor.selectAll(nil)
          editor.insertText(source, replacementRange: editor.selectedRange())
          until("source before copy") { text("body-value") == source }
          editor.selectAll(nil)
          pasteboard.clearContents()
          precondition(editor.writeSelection(to: pasteboard, types: editor.writablePasteboardTypes))
          precondition(pasteboard.string(forType: .string) == source)
          precondition(pasteboard.string(forType: .html)?.contains("Friday") == true)
          editor.setSelectedRange(NSRange(location: source.utf16.count, length: 0))
          precondition(editor.readSelection(from: pasteboard))
          until("exact Markdown round trip") { text("body-value") == source + source }
          pasteboard.clearContents()
          precondition(pasteboard.setString("<b>stay</b>", forType: .html))
          editor.setMarkedText(
            "かな", selectedRange: NSRange(location: 1, length: 0),
            replacementRange: editor.selectedRange())
          precondition(!editor.readSelection(from: pasteboard, type: .html))
          precondition(editor.hasMarkedText())
          editor.insertText("", replacementRange: editor.markedRange())
          editor.selectAll(nil)
          editor.insertText("a海🌊", replacementRange: editor.selectedRange())
          until("original draft after transfer") { text("body-value") == "a海🌊" }
          richTransfer = true
        }
        func checkInlineJPEG() {
          guard
            let attachment = editor.textStorage?.attribute(
              .attachment, at: 4, effectiveRange: nil) as? NSTextAttachment,
            let cg = attachment.image?.cgImage(forProposedRect: nil, context: nil, hints: nil),
            cg.width == 2, cg.height == 1
          else { fatalError("missing inline JPEG") }
          let pixels = NSBitmapImageRep(cgImage: cg)
          guard let dark = pixels.colorAt(x: 0, y: 0)?.usingColorSpace(.sRGB),
            let light = pixels.colorAt(x: 1, y: 0)?.usingColorSpace(.sRGB),
            dark.redComponent < 0.4, light.redComponent > 0.6
          else { fatalError("inline JPEG lost its dark and light pixels") }
        }
        let tile = NSBitmapImageRep(
          bitmapDataPlanes: nil, pixelsWide: 2, pixelsHigh: 1, bitsPerSample: 8,
          samplesPerPixel: 3, hasAlpha: false, isPlanar: false, colorSpaceName: .deviceRGB,
          bytesPerRow: 0, bitsPerPixel: 0)!
        for (x, gray) in [51, 204].enumerated() {
          var rgb = [gray, gray, gray]
          tile.setPixel(&rgb, atX: x, y: 0)
        }
        let jpeg = tile.representation(using: .jpeg, properties: [:])!
        let image = "![](data:image/jpeg;base64," + jpeg.base64EncodedString() + ")"
        editor.setSelectedRange(NSRange(location: 4, length: 0))
        editor.insertText(image, replacementRange: editor.selectedRange())
        precondition(editor.string == "a海🌊\u{fffc}", "inline JPEG")
        until("image source") { text("body-value") == "a海🌊" + image }
        checkInlineJPEG()
        editor.setSelectedRange(NSRange(location: 4, length: 1))
        precondition(host.performAccessiblePress(find("format")!))
        until("plain source") { editor.formatting == nil && editor.string == "a海🌊" + image }
        precondition(editor.selectedRange().length == image.utf16.count)
        precondition(host.performAccessiblePress(find("format")!))
        until("inline again") { editor.string == "a海🌊\u{fffc}" }
        precondition(editor.selectedRange() == NSRange(location: 4, length: 1))
        precondition(editor.editSource == text("body-value"))
        checkInlineJPEG()
      }
      escape()
    }
    key("tab_rows", "\t", 48, awaitRow: 50_000)
    key("end_rows", "\u{f72b}", 119, awaitRow: 99_999)
    checkHeader()
    key("home_rows", "\u{f729}", 115, awaitRow: 50_000)
    key("tab_rows", "\t", 48, awaitRow: 0)

    var missed = 0
    func paced(_ count: Int, hz: Double, keys: Bool = false, _ action: (Int) -> Void) -> Double {
      let clock = ProcessInfo.processInfo
      let start = clock.systemUptime
      var due = start
      for i in 0..<count {
        // Keep key deadlines fixed. A delayed scroll tick cannot replay
        // missed frames in one turn before AppKit can apply a refill.
        if !keys && clock.systemUptime - due >= 1 / hz { due = clock.systemUptime }
        autoreleasepool { action(i) }
        due += 1 / hz
        let wait = due - clock.systemUptime
        if wait > 0 { RunLoop.main.run(until: Date().addingTimeInterval(wait)) }
      }
      return clock.systemUptime - start
    }
    func moveList(to point: Double) {
      precondition(scriptAppScroll(host, list, point))
    }
    func covered() -> Bool {
      let clip = scroll.contentView.bounds
      let mounted = Set(host.testIds.values)
      let lo = max(0, Int(floor(clip.minY / 36)))
      let hi = min(200, Int(ceil(clip.maxY / 36)))
      return lo < hi && (lo..<hi).allSatisfy { mounted.contains("thread-\($0)") }
    }
    func settle() {
      precondition(scriptAppScrollSettle(host, list))
      if macCoreOffMain {
        // Settlement waits for rows and edits that core still owes.
        until("scroll settlement") { !scroll.isLiveScrolling && covered() }
      }
    }
    var late = 0
    var maxLag = 0.0
    func repeatKeys(_ count: Int, period: Double, label: String) -> Double {
      let start = ProcessInfo.processInfo.systemUptime
      // Include worker refills that arrive between keys.
      let before = (created: host.createdViewCount, recycled: host.recycledViewCount)
      let seconds = paced(count, hz: 1 / period, keys: true) { i in
        let lateness = ProcessInfo.processInfo.systemUptime - start - Double(i) * period
        maxLag = max(maxLag, lateness)
        if lateness > period { late += 1 }
        key(label, "j", 38, repeated: true)
        cursor += 1
        if text("cursor") != "Thread \(cursor)" { missed += 1 }
        precondition(selectionVisible(cursor), "selection \(cursor) outside the viewport")
      }
      counts[label]!["created"] = host.createdViewCount - before.created
      counts[label]!["recycled"] = host.recycledViewCount - before.recycled
      return seconds
    }
    func cpuPercent(_ start: clock_t, _ duration: Double) -> Double {
      100 * Double(clock() - start) / (Double(CLOCKS_PER_SEC) * duration)
    }
    let postedBeforeKeys = host.scrollReports.postedCount
    let quietBeforeKeys = host.scrollReports.quietHitCount
    let normalStart = clock()
    let normalSeconds = repeatKeys(40, period: 0.03, label: "repeat_j_30ms")
    let normalCPU = cpuPercent(normalStart, normalSeconds)
    let repeatStart = clock()
    let repeatSeconds = repeatKeys(120, period: 1 / 60, label: "repeat_j_60hz")
    let repeatCPU = cpuPercent(repeatStart, repeatSeconds)
    let followPosted = host.scrollReports.postedCount - postedBeforeKeys
    let followQuiet = host.scrollReports.quietHitCount - quietBeforeKeys
    moveList(to: 0)
    settle()
    let posted = host.scrollReports.postedCount
    let quiet = host.scrollReports.quietHitCount
    let scrollStart = clock()
    let scrollSeconds = paced(240, hz: 120) { i in
      measure("scroll") { moveList(to: Double((i + 1) * 12)) }
    }
    let scrollCPU = cpuPercent(scrollStart, scrollSeconds)
    settle()
    let axis = scroll.mainAxis()
    if abs(axis.offset - 2880) > 1 || find("thread-80") == nil || find("thread-0") != nil {
      fatalError("scroll offset \(axis.offset), maximum \(axis.maximum)")
    }
    let scrollQuiet = host.scrollReports.quietHitCount - quiet
    let scrollPosted = host.scrollReports.postedCount - posted
    moveList(to: 0)
    settle()
    // Full-height, paced travel in both directions. Count coverage before
    // the next input so enqueue time alone cannot pass for presentation.
    var gaps = 0
    var lateTicks = 0
    var lastTick = ProcessInfo.processInfo.systemUptime
    let sweepCPUStart = clock()
    let sweepSeconds = paced(400, hz: 60) { i in
      let now = ProcessInfo.processInfo.systemUptime
      if now - lastTick > 1.5 / 60 { lateTicks += 1 }
      lastTick = now
      if !covered() { gaps += 1 }
      let step = (i + 1) % 200
      let offset = Double(min(step, 200 - step)) * axis.maximum / 100
      measure("sweep") { moveList(to: offset) }
    }
    settle()
    let sweepCPU = cpuPercent(sweepCPUStart, sweepSeconds)
    precondition(abs(scroll.mainAxis().offset) <= 1 && covered())
    let steps = Int(ceil(axis.maximum / 54))
    precondition(steps > 40 && steps < 200)
    for i in 1...steps {
      measure("flick") { moveList(to: min(axis.maximum, Double(i * 54))) }
      if i % 8 == 0 { RunLoop.main.run(until: Date().addingTimeInterval(0.005)) }
    }
    settle()
    precondition(find("thread-199") != nil, "flick failed to reach last row")
    // A burst on one displayed revision must retain the order of all
    // delivered keys. Reading after every event would hide dropped input.
    for (direction, row) in [("k", 144), ("j", 160)] {
      let code: UInt16 = direction == "k" ? 40 : 38
      for _ in 0..<16 {
        host.keyDown(with: keyEvent(direction, code, repeated: true))
      }
      until("burst " + direction) {
        text("cursor") == "Thread \(row)" && selectionVisible(row)
      }
    }
    func showHelp() -> NSPanel {
      precondition(host.performAccessiblePress(find("help")!))
      until("acknowledged showModal") { appOpenDialogsCount(host) == 1 }
      let panel = host.views[find("shortcuts")!]!.window as! NSPanel
      precondition(panel.title == "Keyboard Shortcuts" && panel.canBecomeKey)
      materials.checkHelp(host, find, open: true)
      if visible { until("attached help panel") { panel.sheetParent === window } }
      return panel
    }
    let help = showHelp()
    func helpKey(_ character: String, code: UInt16) -> Bool {
      host.dispatchMacKeyEvent(
        NSEvent.keyEvent(
          with: .keyDown, location: .zero, modifierFlags: [],
          timestamp: ProcessInfo.processInfo.systemUptime, windowNumber: help.windowNumber,
          context: nil, characters: character, charactersIgnoringModifiers: character,
          isARepeat: false, keyCode: code)!)
    }
    guard !helpKey("j", code: 38) else { fatalError("key leaked into the covered inbox") }
    guard helpKey("\u{1B}", code: 53) else { fatalError("dialog missed Escape") }
    until("preventDefault") { text("hint") == "Press Escape to dismiss" }
    precondition(appOpenDialogsCount(host) == 1 && macInputWindow(host) === help)
    materials.checkHelp(host, find, open: true)
    help.cancelOperation(nil)
    until("close without a cancel edit") {
      appOpenDialogsCount(host) == 0 && text("help-closes") == "Closed 1"
    }
    let reopened = showHelp()
    help.cancelOperation(nil)
    if macCoreOffMain {
      let node = find("shortcuts")!
      let dialogs = host.dialogHostStorage as! MacDialogHost
      dialogs.resolveClose(
        node, request: 2, generation: host.snapshot!.node(node)!.generation, allowed: true)
    }
    precondition(macInputWindow(host) === reopened && reopened !== help)
    precondition(host.performAccessiblePress(find("done-help")!))
    until("acknowledged close") {
      appOpenDialogsCount(host) == 0 && text("help-closes") == "Closed 2"
    }
    materials.checkHelp(host, find, open: false)
    print("Checked dialog commands, cancel veto, dismissal and reopen on the mail window")
    // A layout may produce different characters at the same physical key position.
    // Check this after the cold shortcut measurement to avoid initializing keyboard services.
    let chords: [(String, String, NSEvent.ModifierFlags, String)] = [
      ("k", "k", .command, "Meta+K"),
      ("ä", "ä", .command, "Meta+ä"),
      ("+", "+", [.command, .shift], "Meta+Shift+Plus"),
      ("", "e", [.command, .option], "Meta+Option+E"),
    ]
    for (characters, logicalKey, flags, chord) in chords {
      let event = NSEvent.keyEvent(
        with: .keyDown, location: .zero, modifierFlags: flags,
        timestamp: ProcessInfo.processInfo.systemUptime, windowNumber: window.windowNumber,
        context: nil, characters: characters, charactersIgnoringModifiers: logicalKey,
        isARepeat: false, keyCode: 40)!
      precondition(
        MacKeyChord.from(event) == MacKeyChord.parse(chord),
        "shortcut retranslated the event using the physical key code")
    }
    var timings = [String: [String: Any]]()
    for (label, values) in samples {
      let sorted = values.sorted()
      func percentile(_ p: Double) -> Double {
        sorted[Int(ceil(p * Double(sorted.count))) - 1]
      }
      timings[label] = [
        "n": sorted.count, "p50_ms": percentile(0.5), "p95_ms": percentile(0.95),
        "max_ms": sorted.last!, "over_8_33ms": sorted.filter { $0 > 1000 / 120 }.count,
        "over_16ms": sorted.filter { $0 > 16 }.count,
        "over_100ms": sorted.filter { $0 > 100 }.count, "work": counts[label] ?? [:],
      ]
    }
    var report: [String: Any] = [
      "rich_transfer": richTransfer,
      "worker": macCoreOffMain, "sweep_late": lateTicks, "sweep_gaps": gaps,
      "sweep_cpu_pct": sweepCPU,
      "startup_settle_ms": settleTime, "visible": visible, "launch_rows_ms": launch,
      "launch_first_key_ms": usable, "launch_ready_ms": ready, "initial_mounted": rows,
      "repeat_30ms_cpu_pct": normalCPU, "repeat_60hz_cpu_pct": repeatCPU,
      "scroll_cpu_pct": scrollCPU,
      "follow_posted": followPosted, "follow_quiet": followQuiet,
      "viewport_rows": required, "covers_viewport": coversViewport,
      "repeat_30ms_seconds": normalSeconds, "late_keys": late, "max_key_lag_ms": maxLag * 1000,
      "missed_moves": missed, "repeat_seconds": repeatSeconds, "scroll_seconds": scrollSeconds,
      "scroll_quiet": scrollQuiet,
      "scroll_posted": scrollPosted,
      "actions": timings,
      "tab_rows_ms": samples["tab_rows"]!,
    ]
    if observeEdit { report["first_palette_edit_turn"] = firstPaletteEditTurn }
    report["tracking_areas"] = ownedTrackingAreas(host)
    report["key_loop_rebuilds"] = host.keyLoopRebuildCount
    var usage = rusage()
    precondition(getrusage(RUSAGE_SELF, &usage) == 0)
    report["peak_rss_bytes"] = usage.ru_maxrss
    if visible {
      let cpu = clock()
      let start = ProcessInfo.processInfo.systemUptime
      RunLoop.main.run(until: Date().addingTimeInterval(5))
      report["idle_cpu_pct"] = cpuPercent(cpu, ProcessInfo.processInfo.systemUptime - start)
    }
    checkClampedFrames()
    checkTruncatedSubjects(in: scroll.flippedDoc)

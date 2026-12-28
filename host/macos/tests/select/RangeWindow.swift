extension ExactMacAppDelegate {
  @MainActor func exerciseWindow() {
    guard let window, !window.isVisible, let host = sessionView, let scene = host.snapshot,
      let range = host.views.values.compactMap({ $0 as? SceneRangeView }).first,
      let cell = range.slider.cell as? NSSliderCell,
      let refine = scene.order.first(where: { scene.name($0) == "Refine" }),
      let anyStep = scene.order.first(where: { scene.name($0) == "Any step" }),
      let lock = scene.order.first(where: { scene.name($0) == "Lock" }),
      let extend = scene.order.first(where: { scene.name($0) == "Extend" }),
      let plain = scene.order.first(where: { scene.name($0) == "Plain" })
    else { fatalError("missing range controls") }
    let slider = range.slider
    func check(_ value: String, _ actions: Int, line: UInt = #line) {
      let expected = "\(value)/\(value) \(actions)/\(actions)"
      let texts = scene.order.map { scene.text($0) }
      guard texts.contains(expected), slider.doubleValue == Double(value) else {
        fatalError(
          "line \(line) expected \(expected), got \(texts) and slider \(slider.doubleValue)")
      }
    }
    func arrow(_ key: Int, _ code: UInt16) {
      let chars = String(UnicodeScalar(key)!)
      let event = NSEvent.keyEvent(
        with: .keyDown, location: .zero, modifierFlags: [.function, .numericPad], timestamp: 0,
        windowNumber: window.windowNumber, context: nil, characters: chars,
        charactersIgnoringModifiers: chars, isARepeat: false, keyCode: code)!
      slider.interpretKeyEvents([event])
    }
    func fills(from neutral: Double) {
      guard #available(macOS 26, *) else { return }
      guard abs(slider.neutralValue - neutral) < 1e-3 else {
        fatalError("filled from \(slider.neutralValue), expected \(neutral)")
      }
    }
    func dragPastLimit() {
      range.trackDrag {
        for _ in 0..<2 {
          slider.doubleValue = 180
          precondition(slider.sendAction(slider.action, to: slider.target))
          precondition(slider.doubleValue == 100)
        }
      }
    }
    fills(from: 100)
    check("100", 0)
    _ = cell.accessibilityPerformIncrement()
    check("100", 0)
    arrow(NSRightArrowFunctionKey, 124)
    check("100", 0)
    slider.doubleValue = 99
    precondition(slider.sendAction(slider.action, to: slider.target))
    check("100", 0)
    slider.doubleValue = 180
    precondition(slider.sendAction(slider.action, to: slider.target))
    check("100", 0)
    dragPastLimit()
    check("100", 0)
    arrow(NSLeftArrowFunctionKey, 123)
    check("95", 1)
    dragPastLimit()
    check("100", 2)
    precondition(slider.maxValue == 200 && host.performAccessiblePress(extend))
    check("100", 2)
    _ = cell.accessibilityPerformIncrement()
    check("105", 3)
    _ = cell.accessibilityPerformDecrement()
    check("100", 4)
    arrow(NSRightArrowFunctionKey, 124)
    check("105", 5)
    arrow(NSLeftArrowFunctionKey, 123)
    check("100", 6)
    precondition(host.performAccessiblePress(refine))
    _ = cell.accessibilityPerformIncrement()
    check("100.25", 7)
    _ = cell.accessibilityPerformDecrement()
    check("100", 8)
    precondition(host.performAccessiblePress(lock))
    _ = cell.accessibilityPerformIncrement()
    check("100", 8)
    precondition(host.performAccessiblePress(lock))
    precondition(slider.isContinuous && slider.numberOfTickMarks == 0)
    slider.doubleValue = 100.2
    precondition(slider.doubleValue == 100.2 && slider.sendAction(slider.action, to: slider.target))
    check("100.25", 9)
    precondition(range.setValueFromScript("200"))
    check("200", 10)
    _ = cell.accessibilityPerformDecrement()
    check("199.75", 11)
    precondition(range.setValueFromScript("50"))
    check("50", 12)
    _ = cell.accessibilityPerformIncrement()
    check("50.25", 13)
    precondition(host.performAccessiblePress(anyStep))
    guard slider.altIncrementValue == 0 else {
      fatalError("step=any kept the previous increment of \(slider.altIncrementValue)")
    }
    precondition(host.performAccessiblePress(refine))
    arrow(NSUpArrowFunctionKey, 126)
    check("50.5", 14)
    arrow(NSDownArrowFunctionKey, 125)
    check("50.25", 15)
    fills(from: 100)
    precondition(host.performAccessiblePress(plain))
    fills(from: 50)
    window.layoutIfNeeded()
    func edges(_ expected: String) {
      let texts = scene.order.map { scene.text($0) }
      guard texts.contains("edges=\(expected)") else { fatalError("got \(texts)") }
    }
    edges("")
    func mouse(_ type: NSEvent.EventType) -> NSEvent {
      let knob = cell.knobRect(flipped: slider.isFlipped)
      let point = slider.convert(NSPoint(x: knob.midX, y: knob.midY), to: nil)
      return NSEvent.mouseEvent(
        with: type, location: point, modifierFlags: [],
        timestamp: ProcessInfo.processInfo.systemUptime,
        windowNumber: window.windowNumber, context: nil, eventNumber: 1, clickCount: 1, pressure: 1)!
    }
    precondition(range.setValueFromScript("50"))
    NSApp.postEvent(mouse(.leftMouseUp), atStart: true)
    slider.mouseDown(with: mouse(.leftMouseDown))
    edges("DU")
    let seek = scene.order.first { scene.name($0) == "Seek" }!
    precondition(host.performAccessiblePress(seek))
    check("2", 0)
    func move(_ value: Double) {
      slider.doubleValue = value
      precondition(slider.sendAction(slider.action, to: slider.target))
    }
    range.trackDrag(mouse(.leftMouseDown)) {
      move(4)
      move(2)
    }
    edges("DUDIIU")
    func counts(_ expected: String) {
      let texts = scene.order.map { scene.text($0) }
      guard texts.contains(expected) else { fatalError("expected \(expected), got \(texts)") }
    }
    counts("2/2 2/0")
    range.trackDrag(mouse(.leftMouseDown)) {
      move(4)
      host.pointerInput.end(host)
      move(5)
    }
    edges("DUDIIUDIC")
    counts("2/2 3/0")
    range.trackDrag(mouse(.leftMouseDown)) {
      move(4)
      precondition(host.performAccessiblePress(lock))
    }
    edges("DUDIIUDICDIC")
    counts("2/2 4/0")
    precondition(host.performAccessiblePress(lock))
    range.trackDrag(mouse(.leftMouseDown)) { move(4) }
    edges("DUDIIUDICDICDIUV")
    counts("4/4 5/1")
    range.trackDrag(mouse(.leftMouseDown)) {
      range.resetForRecycle(newId: 42)
      move(3)
    }
    edges("DUDIIUDICDICDIUVD")
    fills(from: 0)
    precondition(slider.altIncrementValue == 0)
  }
}

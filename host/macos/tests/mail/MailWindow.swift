extension ExactMacAppDelegate {
  private func checkClampedFrames() {
    let preview = NSAttributedString(
      string: String(repeating: "Preview for a meeting. 🏔️ Next week at 10. ", count: 100),
      attributes: [.font: NSFont.systemFont(ofSize: 13)])
    for (width, limit): (CGFloat, Int) in [(280, 256), (800, 768)] {
      let fit = macTextFit(preview, width: width, clamp: 2, lineHeight: 16)
      guard case .frame(let short) = fit else { fatalError("discarded layout at \(width)") }
      precondition(CTFrameGetStringRange(short).length <= limit, "shaped the whole preview")
    }
    for (content, width) in [
      (String(repeating: "Word", count: 400), 130.0),
      (String(repeating: "Word ", count: 400), 20_000),
      (String(repeating: "123.456 ", count: 400) + "متابعة", 130),
      (String(repeating: "امتداد النص ", count: 400), 130),
    ] {
      let text = NSAttributedString(
        string: content, attributes: [.font: NSFont.systemFont(ofSize: 13)])
      let fit = macTextFit(text, width: width, clamp: 2, lineHeight: nil)
      guard case .line(let probe) = fit else { fatalError("lost preview context") }
      precondition(CTLineGetStringRange(probe).length == text.length)
      let (frame, _) = macTextFrame(text, width: width, clamp: 2)
      precondition(CTFrameGetStringRange(frame).length == text.length, "cut off needed context")
    }
    for (size, width): (CGFloat, CGFloat) in [(13, 130.5), (93, 930.5), (13, 800)] {
      let text = NSAttributedString(
        string: String(repeating: "Preview 🏔️ for the next meeting. ", count: 600),
        attributes: [.font: NSFont.systemFont(ofSize: size)])
      let (full, fullHeight) = macTextFrame(text, width: width, clamp: 0)
      let reference = CTFrameGetLines(full) as! [CTLine]
      precondition(reference.count > 100)
      for clamp in 1...3 {
        let (frame, height) = macTextFrame(text, width: width, clamp: clamp)
        let lines = CTFrameGetLines(frame) as! [CTLine]
        precondition(lines.count > clamp, "missed overflow after the last visible line")
        precondition(lines.count <= 12, "laid out \(lines.count) lines for a \(clamp)-line preview")
        if size == 13 {
          let limit = width == 800 ? 960 : 512
          precondition(CTFrameGetStringRange(frame).length < limit, "preview too long")
          let end = macTruncationEnd(
            lines, from: clamp - 1, width: width, text: text.string as NSString)
          precondition(end < (width == 800 ? limit : 250), "unbounded tail")
          let hidden = CTLineGetStringRange(lines[clamp])
          precondition(end >= hidden.location + hidden.length, "lost the tightening context")
        }
        for i in 0..<clamp {
          let range = CTLineGetStringRange(lines[i])
          let expected = CTLineGetStringRange(reference[i])
          precondition(range.location == expected.location && range.length == expected.length)
          var a = CGPoint.zero
          var b = CGPoint.zero
          CTFrameGetLineOrigins(frame, CFRange(location: i, length: 1), &a)
          CTFrameGetLineOrigins(full, CFRange(location: i, length: 1), &b)
          precondition(a.x == b.x && height - a.y == fullHeight - b.y, "moved a visible line")
        }
      }
    }
  }

  @MainActor private func checkTruncatedSubjects(in document: NSView) {
    // Offscreen rows defer drawing until they approach the viewport.
    let label = SceneTextView(frame: document.visibleRect)
    document.addSubview(label)
    defer { label.removeFromSuperview() }
    let subject = "Customer escalation: missing recurring events in the shared calendar"
    let cases: [(String, CGFloat, CGFloat, NSTextAlignment)] = [
      ("Inbox", 308, 13, .left),
      (subject, 308, 13, .left),
      (String(repeating: subject, count: 100), 308, 13, .left),
      (String(repeating: "123.456 789 :- 111 ", count: 80) + "متابعة", 129, 13, .natural),
      (String(repeating: "عربي", count: 80), 7, 11, .left),
      (String(repeating: "المواعيد 📆 القادمة غدًا.", count: 80), 165.5, 13, .right),
      (String(repeating: "明日の予定について。", count: 120), 169, 12, .center),
      ("Résumé · Project milestones and follow-up dates", 169.5, 12, .right),
      ("UninterruptedStringOfLettersThatDoesNotFit", 163, 16, .center),
      ("🗓️ Planning next week's handoff and release", 164, 13, .left),
      ("Inbox\n" + subject, 308, 13, .left),
      ("Inbox\n" + String(repeating: subject + " ", count: 99) + subject, 308, 13, .left),
    ]
    for (text, width, size, alignment) in cases {
      let twoLines = text.contains("\n")
      let font = NSFont.systemFont(ofSize: size, weight: .semibold)
      label.setFrameSize(NSSize(width: width, height: twoLines ? 32 : 28))
      label.configure(
        text: text, font: font, lightInk: 0x0000_00ff, darkInk: 0x0000_00ff, hasInk: true,
        alignment: alignment, decoration: 0, spacing: 0, lineHeight: twoLines ? 16 : nil,
        clamp: twoLines ? 2 : 1, ellipsis: true, whitespace: SceneKernelWhiteSpace.preline.rawValue)
      label.updateLayer()
      let image = label.layer!.contents! as! CGImage
      let scale = label.layer!.contentsScale
      func reference(_ tighten: Bool) -> Data {
        let context = CGContext(
          data: nil, width: image.width, height: image.height, bitsPerComponent: 8,
          bytesPerRow: 0, space: macWindowRGBSpace(label.window),
          bitmapInfo: CGImageAlphaInfo.premultipliedFirst.rawValue
            | CGBitmapInfo.byteOrder32Little.rawValue)!
        context.scaleBy(x: scale, y: scale)
        NSGraphicsContext.saveGraphicsState()
        defer { NSGraphicsContext.restoreGraphicsState() }
        NSGraphicsContext.current = NSGraphicsContext(cgContext: context, flipped: false)
        let paragraph = NSMutableParagraphStyle()
        paragraph.alignment = alignment
        paragraph.lineBreakMode = .byTruncatingTail
        paragraph.allowsDefaultTighteningForTruncation = tighten
        (text as NSString).draw(
          with: label.bounds, options: [.usesLineFragmentOrigin, .usesFontLeading],
          attributes: [.font: font, .paragraphStyle: paragraph, .foregroundColor: NSColor.black])
        return context.makeImage()!.dataProvider!.data! as Data
      }
      let expected = reference(true)
      let loose = reference(false)
      if text == subject { precondition(expected != loose, "reference lost its truncation case") }
      if text == "Inbox" { precondition(expected == loose) }
      let actual = image.dataProvider!.data! as Data
      guard actual == expected else {
        let changed = zip(actual, expected).filter(!=).count
        fatalError("\(text): \(changed) bytes differ from AppKit, loose match \(actual == loose)")
      }
      precondition(label.accessibilityLabel() == text)
      label.updateLayer()
      precondition((label.layer!.contents as! CGImage) === image, "redrew a cached subject")
    }
  }
}

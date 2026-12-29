@_spi(Picker) import ExactAppModules
import ExactModules
import Foundation
import UniformTypeIdentifiers

#if os(macOS)
  import AppKit
#else
  import UIKit
#endif

extension ExactClipboardModule {
  func readImage(context call: CallContext, args _: ExactClipboard_ReadImageArgs) async throws
    -> ClipboardImage
  {
    #if os(macOS)
      let active = NSApp?.isActive == true
    #else
      let active = UIApplication.shared.applicationState == .active
    #endif
    return try await pastePicture(call, active: active)
  }

  func pastePicture(
    _ call: CallContext, active: Bool, board: String? = nil,
    directory: URL? = nil
  ) async throws -> ClipboardImage {
    guard call.foreground, call.userActivation, active, context.isLive?() != false else {
      throw ModuleCallError.declaredRefusal(reason: "Paste needs a press in the foreground")
    }
    let batch = (directory ?? pictureFolder()).appendingPathComponent(UUID().uuidString)
    do {
      guard let size = try await savePicture(board, batch) else {
        return ClipboardImage(path: nil, type: nil, width: nil, height: nil)
      }
      try Task.checkCancellation()
      let path = "app:/tmp/picked/\(batch.lastPathComponent)/image.png"
      try context.registerPickedFiles(batch, paths: [(path, "png")], for: call)
      return ClipboardImage(
        path: path, type: "image/png", width: Double(size.width), height: Double(size.height))
    } catch {
      try? FileManager.default.removeItem(at: batch)
      throw error
    }
  }
}

private func pictureFolder() -> URL {
  var tmp = FileManager.default.temporaryDirectory
  #if os(macOS)
    tmp.appendPathComponent(Bundle.main.bundleIdentifier ?? UUID().uuidString)
  #endif
  return tmp.appendingPathComponent("picked")
}

// A provider can block while it supplies the bytes or while iOS asks for permission.
private nonisolated func savePicture(_ name: String?, _ batch: URL) async throws -> (
  width: Int, height: Int
)? {
  try Task.checkCancellation()
  guard let data = try pictureData(name) else { return nil }
  try Task.checkCancellation()
  let png = try ClipboardPicture.png(data)
  try Task.checkCancellation()
  do {
    try FileManager.default.createDirectory(at: batch, withIntermediateDirectories: true)
    try png.data.write(to: batch.appendingPathComponent("image.png"), options: .withoutOverwriting)
  } catch {
    throw ModuleCallError.custom(code: "SAVE_FAILED", message: "Cannot save the pasted picture")
  }
  return (png.width, png.height)
}

private func pictureData(_ name: String?) throws -> Data? {
  let withheld = ModuleCallError.permissionDenied(detail: "The clipboard picture was withheld")
  #if os(macOS)
    let board = name.map { NSPasteboard(name: .init($0)) } ?? .general
    for item in board.pasteboardItems ?? [] {
      guard
        let type = item.types.first(where: { UTType($0.rawValue)?.conforms(to: .image) == true })
      else { continue }
      guard let data = item.data(forType: type) else { throw withheld }
      return data
    }
    return nil
  #else
    let board: UIPasteboard
    if let name {
      guard let named = UIPasteboard(name: .init(name), create: false) else { throw withheld }
      board = named
    } else {
      board = .general
    }
    guard board.hasImages else { return nil }
    for (index, types) in (board.types(forItemSet: nil) ?? []).enumerated() {
      guard let type = types.first(where: { UTType($0)?.conforms(to: .image) == true }) else {
        continue
      }
      guard
        let data = board.data(forPasteboardType: type, inItemSet: IndexSet(integer: index))?.first
      else { throw withheld }
      return data
    }
    throw withheld
  #endif
}

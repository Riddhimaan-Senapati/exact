import Darwin
import Foundation

struct KvStore {
  let root: URL
  private let manager = FileManager.default

  func locked<T>(_ use: (KvStore) throws -> T) throws -> T {
    try manager.createDirectory(at: root, withIntermediateDirectories: true)
    let fd = open(root.path, O_RDONLY | O_DIRECTORY | O_NOFOLLOW)
    guard fd >= 0 else { throw CocoaError(.fileReadNoPermission) }
    defer { close(fd) }
    guard flock(fd, LOCK_EX) == 0 else { throw CocoaError(.fileLocking) }
    try Task.checkCancellation()
    return try use(self)
  }

  private func file(_ key: String) throws -> (URL, Bool) {
    guard
      key.range(of: #"\A[A-Za-z0-9_-][A-Za-z0-9._:-]{0,190}\z"#, options: .regularExpression) != nil
    else { throw CocoaError(.fileWriteInvalidFileName) }
    let encoded = Data(key.utf8).base64EncodedString()
      .replacingOccurrences(of: "+", with: "-")
      .replacingOccurrences(of: "/", with: "_")
      .replacingOccurrences(of: "=", with: "")
    let path = root.appendingPathComponent(encoded + ".kv")
    do {
      let attrs = try manager.attributesOfItem(atPath: path.path)
      guard attrs[.type] as? FileAttributeType == .typeRegular else {
        throw CocoaError(.fileReadNoPermission)
      }
      return (path, true)
    } catch CocoaError.fileReadNoSuchFile {
      return (path, false)
    }
  }

  private func decodeKey(_ fileName: String) -> String? {
    guard fileName.hasSuffix(".kv") else { return nil }
    var b64 = String(fileName.dropLast(3))
      .replacingOccurrences(of: "-", with: "+")
      .replacingOccurrences(of: "_", with: "/")
    while b64.count % 4 != 0 { b64.append("=") }
    guard let data = Data(base64Encoded: b64) else { return nil }
    return String(data: data, encoding: .utf8)
  }

  func get(_ key: String) throws -> String? {
    let (path, exists) = try file(key)
    guard exists else { return nil }
    return try String(contentsOf: path, encoding: .utf8)
  }

  func set(_ key: String, _ value: String) throws {
    let (path, _) = try file(key)
    try Data(value.utf8).write(to: path, options: .atomic)
  }

  func remove(_ key: String) throws -> Bool {
    let (path, exists) = try file(key)
    if exists { try manager.removeItem(at: path) }
    return exists
  }

  func list(prefix: String) throws -> [String] {
    try manager.contentsOfDirectory(atPath: root.path).compactMap { name in
      guard let key = decodeKey(name), (try? file(key).1) == true else { return nil }
      return key.hasPrefix(prefix) ? key : nil
    }.sorted()
  }
}

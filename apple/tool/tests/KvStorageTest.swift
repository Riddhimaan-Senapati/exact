import Foundation

@MainActor class ExactModule { func destroy() {} }
struct CallContext {}
struct LocalKvStorage_GetItemArgs { let key: String; let persistent: Bool }
struct LocalKvStorage_SetItemArgs { let key: String; let value: String; let persistent: Bool }
struct LocalKvStorage_RemoveItemArgs { let key: String; let persistent: Bool }
struct LocalKvStorage_ListKeysArgs { let prefix: String; let persistent: Bool }

@main struct Test {
  @MainActor static func main() async throws {
    let root = URL(fileURLWithPath: CommandLine.arguments[1], isDirectory: true)
    let call = CallContext()

    // Two concurrent sessions keep separate session values.
    let sessionA = KvStorageModule()
    let sessionB = KvStorageModule()
    let setA = try await sessionA.setItem(context: call, args: .init(key: "draft", value: "from-a", persistent: false))
    precondition(setA)
    let getA1 = try await sessionA.getItem(context: call, args: .init(key: "draft", persistent: false))
    precondition(getA1 == "from-a")
    let getB1 = try await sessionB.getItem(context: call, args: .init(key: "draft", persistent: false))
    precondition(getB1 == nil)
    let setB = try await sessionB.setItem(context: call, args: .init(key: "draft", value: "from-b", persistent: false))
    precondition(setB)
    let getA2 = try await sessionA.getItem(context: call, args: .init(key: "draft", persistent: false))
    precondition(getA2 == "from-a")
    let getB2 = try await sessionB.getItem(context: call, args: .init(key: "draft", persistent: false))
    precondition(getB2 == "from-b")
    let keysA = try await sessionA.listKeys(context: call, args: .init(prefix: "dr", persistent: false))
    precondition(keysA == ["draft"])
    let remA = try await sessionA.removeItem(context: call, args: .init(key: "draft", persistent: false))
    precondition(remA)
    let getA3 = try await sessionA.getItem(context: call, args: .init(key: "draft", persistent: false))
    precondition(getA3 == nil)
    let getB3 = try await sessionB.getItem(context: call, args: .init(key: "draft", persistent: false))
    precondition(getB3 == "from-b")

    // Only persistent values survive relaunch (a new module instance on the same store root).
    let beforeRelaunch = KvStorageModule()
    let setTemp = try await beforeRelaunch.setItem(context: call, args: .init(key: "temp", value: "ephemeral", persistent: false))
    precondition(setTemp)
    let setPref = try await beforeRelaunch.setItem(context: call, args: .init(key: "theme:mode", value: "dark", persistent: true))
    precondition(setPref)
    beforeRelaunch.destroy()
    let tempAfterDestroy = try await beforeRelaunch.getItem(context: call, args: .init(key: "temp", persistent: false))
    precondition(tempAfterDestroy == nil)

    let afterRelaunch = KvStorageModule()
    let tempAfterRelaunch = try await afterRelaunch.getItem(context: call, args: .init(key: "temp", persistent: false))
    precondition(tempAfterRelaunch == nil)
    let prefAfterRelaunch = try await afterRelaunch.getItem(context: call, args: .init(key: "theme:mode", persistent: true))
    precondition(prefAfterRelaunch == "dark")
    let prefKeys = try await afterRelaunch.listKeys(context: call, args: .init(prefix: "theme:", persistent: true))
    precondition(prefKeys == ["theme:mode"])
    let remPref1 = try await afterRelaunch.removeItem(context: call, args: .init(key: "theme:mode", persistent: true))
    precondition(remPref1)
    let remPref2 = try await afterRelaunch.removeItem(context: call, args: .init(key: "theme:mode", persistent: true))
    precondition(!remPref2)
    let prefAfterRemove = try await afterRelaunch.getItem(context: call, args: .init(key: "theme:mode", persistent: true))
    precondition(prefAfterRemove == nil)

    // Reject invalid keys in persistent storage.
    let store = KvStore(root: root)
    for bad in ["../bad", ".hidden", "a/b", "a\\b", "", "a\n"] {
      let ok = try? store.locked { try $0.set(bad, "x"); return true }
      precondition(ok == nil)
    }
  }
}

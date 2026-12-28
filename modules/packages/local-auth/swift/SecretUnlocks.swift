// The kept store's side of `authenticate`'s `secret` option (LLP 1172.009.000 D4). The app's
// session keeps the unlocks; these calls reach it by name, because every app that links this
// adapter links the session.

import Foundation
import LocalAuthentication
import Security

@_silgen_name("exact_secret_unlock_policy")
private func exactSecretUnlockPolicy(_ name: UnsafePointer<UInt8>?, _ len: Int) -> UInt64

@_silgen_name("exact_secret_unlock_leave")
private func exactSecretUnlockLeave(
  _ owner: UInt64, _ name: UnsafePointer<UInt8>?, _ len: Int, _ context: UnsafeRawPointer?
) -> Bool

@_silgen_name("exact_secret_unlock_end")
private func exactSecretUnlockEnd(_ owner: UInt64)

@_silgen_name("exact_secret_unlock_expire")
private func exactSecretUnlockExpire()

/// The unlocks of the app's kept store. An unlock that no operation takes ends after the
/// store's limit of 10 seconds.
struct KeptSecretUnlocks: SecretUnlocking {
  func policy(_ name: String) -> SecAccessControlCreateFlags? {
    var name = name
    let flags = name.withUTF8 { exactSecretUnlockPolicy($0.baseAddress, $0.count) }
    return flags == 0 ? nil : SecAccessControlCreateFlags(rawValue: UInt(flags))
  }

  func leave(_ context: LAContext, name: String, owner: UInt64) -> Bool {
    var name = name
    let retained = UnsafeRawPointer(Unmanaged.passRetained(context).toOpaque())
    let left = name.withUTF8 {
      exactSecretUnlockLeave(owner, $0.baseAddress, $0.count, retained)
    }
    if left {
      DispatchQueue.global().asyncAfter(deadline: .now() + 11) { exactSecretUnlockExpire() }
    }
    return left
  }

  func end(owner: UInt64) {
    exactSecretUnlockEnd(owner)
  }
}

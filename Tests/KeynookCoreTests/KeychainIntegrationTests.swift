import Foundation
import Testing

@testable import KeynookCore

/// Talks to the real login Keychain under a throwaway service prefix. Run it with
/// KEYNOOK_KEYCHAIN_TESTS=1 swift test.
@Suite(.enabled(if: ProcessInfo.processInfo.environment["KEYNOOK_KEYCHAIN_TESTS"] == "1"))
struct KeychainIntegrationTests {
  @Test func storesReadsListsAndRemovesAnItem() throws {
    let store = KeychainStore(servicePrefix: "keynook-test-\(UUID().uuidString)")
    let key = name("ROUND_TRIP")
    let value = secret(#"it's "quoted" $HOME \back\slash ключ ✓ # not a comment"#)
    defer { _ = try? store.removeValue(for: key) }

    #expect(try store.value(for: key) == nil)
    try store.setValue(value, for: key)
    #expect(try store.value(for: key) == value)
    try store.setValue(secret("second"), for: key)
    #expect(try store.value(for: key) == secret("second"))
    #expect(try store.storedNames() == ["ROUND_TRIP"])
    #expect(try store.removeValue(for: key))
    #expect(try store.removeValue(for: key) == false)
  }
}

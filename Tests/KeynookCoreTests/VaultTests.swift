import Foundation
import Synchronization
import Testing

@testable import KeynookCore

@Suite struct VaultTests {
  let directory: TemporaryDirectory
  let store = MemoryStore()
  let session = MemorySession()
  let vault: Vault

  init() throws {
    directory = try TemporaryDirectory()
    vault = Vault(
      registry: Registry(file: directory.url.appending(path: "keys")), store: store,
      session: session)
  }

  @Test func addStoresRegistersAndPublishes() throws {
    #expect(try vault.add(name("GH_TOKEN"), value: secret("ghp_one")) == .published)
    #expect(try vault.names() == [name("GH_TOKEN")])
    #expect(try store.value(for: name("GH_TOKEN")) == secret("ghp_one"))
    #expect(try session.value(of: name("GH_TOKEN")) == "ghp_one")
  }

  @Test func addRefusesAKeyThatExists() throws {
    _ = try vault.add(name("GH_TOKEN"), value: secret("ghp_one"))
    #expect(throws: KeynookError.self) { try vault.add(name("GH_TOKEN"), value: secret("other")) }
    #expect(try store.value(for: name("GH_TOKEN")) == secret("ghp_one"))
  }

  @Test func updateNeedsARegisteredKey() {
    #expect(throws: KeynookError.self) { try vault.update(name("GH_TOKEN"), value: secret("x")) }
    #expect(store.items.withLock { $0.isEmpty })
  }

  @Test func removeDeletesEverywhere() throws {
    _ = try vault.add(name("GH_TOKEN"), value: secret("ghp_one"))
    let removal = try vault.remove(name("GH_TOKEN"))
    #expect(removal == Removal(hadValue: true, session: .published))
    #expect(try vault.names().isEmpty)
    #expect(try store.value(for: name("GH_TOKEN")) == nil)
    #expect(try session.value(of: name("GH_TOKEN")) == nil)
  }

  @Test func renameKeepsTheValueAndThePlaceInTheList() throws {
    _ = try vault.add(name("A_KEY"), value: secret("a"))
    _ = try vault.add(name("OLD_KEY"), value: secret("old-value"))
    _ = try vault.add(name("Z_KEY"), value: secret("z"))
    #expect(try vault.rename(name("OLD_KEY"), to: name("NEW_KEY")) == .published)
    #expect(try vault.names() == [name("A_KEY"), name("NEW_KEY"), name("Z_KEY")])
    #expect(try store.value(for: name("NEW_KEY")) == secret("old-value"))
    #expect(try store.value(for: name("OLD_KEY")) == nil)
    #expect(try session.value(of: name("OLD_KEY")) == nil)
    #expect(try session.value(of: name("NEW_KEY")) == "old-value")
  }

  @Test func renameRefusesATakenName() throws {
    _ = try vault.add(name("A_KEY"), value: secret("a"))
    _ = try vault.add(name("B_KEY"), value: secret("b"))
    #expect(throws: KeynookError.self) { try vault.rename(name("A_KEY"), to: name("B_KEY")) }
    #expect(try store.value(for: name("B_KEY")) == secret("b"))
  }

  @Test func statusComparesTheSessionWithTheStore() throws {
    for key in ["CURRENT", "STALE", "ABSENT", "MISSING", "LOCKED"] {
      _ = try vault.add(name(key), value: secret("value-\(key)"))
    }
    session.values.withLock {
      $0["STALE"] = "old"
      $0.removeValue(forKey: "ABSENT")
    }
    _ = try store.removeValue(for: name("MISSING"))
    store.unreadable.withLock { _ = $0.insert("LOCKED") }

    let statuses = vault.status(of: try vault.names())
    #expect(statuses.map(\.name.rawValue) == ["CURRENT", "STALE", "ABSENT", "MISSING", "LOCKED"])
    #expect(statuses.map(\.session) == [.current, .stale, .absent, .stale, .stale])
    #expect(statuses[3].stored == .missing)
    #expect(statuses[4].stored == .failed(KeynookError("locked")))
  }

  @Test func publishAllReportsKeysWithNoValue() throws {
    _ = try vault.add(name("A_KEY"), value: secret("a"))
    _ = try vault.add(name("B_KEY"), value: secret("b"))
    _ = try store.removeValue(for: name("B_KEY"))
    session.values.withLock { $0.removeAll() }
    let results = try vault.publishAll()
    #expect(results.map(\.outcome) == [.published, .missing])
    #expect(try session.value(of: name("A_KEY")) == "a")
  }

  @Test func importCopiesApienvKeysAndLeavesItAlone() throws {
    let legacyFile = directory.url.appending(path: "api_env.keys")
    try "# names\nOLD_ONE\nOLD_TWO\nALREADY\n".write(
      to: legacyFile, atomically: true, encoding: .utf8)
    let legacyStore = MemoryStore()
    try legacyStore.setValue(secret("one"), for: name("OLD_ONE"))
    try legacyStore.setValue(secret("legacy"), for: name("ALREADY"))
    _ = try vault.add(name("ALREADY"), value: secret("keynook"))

    let importer = ApienvImport(registry: Registry(file: legacyFile), store: legacyStore)
    let preview = try importer.run(into: vault, dryRun: true)
    #expect(preview.imported == [name("OLD_ONE")])
    #expect(try vault.names() == [name("ALREADY")])

    let report = try importer.run(into: vault, dryRun: false)
    #expect(report.imported == [name("OLD_ONE")])
    #expect(report.missing == [name("OLD_TWO")])
    #expect(report.alreadyInKeynook == [name("ALREADY")])
    #expect(try vault.value(of: name("OLD_ONE")) == secret("one"))
    #expect(try vault.value(of: name("ALREADY")) == secret("keynook"))
    #expect(legacyStore.items.withLock { $0.count } == 2)
  }
}

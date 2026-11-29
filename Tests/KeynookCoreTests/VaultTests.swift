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

    let statuses = try vault.status()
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

  @Test func shellsScopeKeepsAKeyOutOfTheSession() throws {
    #expect(
      try vault.add(name("SHELL_ONLY"), value: secret("s"), scope: .shells) == .keptOutOfApps)
    #expect(try session.value(of: name("SHELL_ONLY")) == nil)
    #expect(try vault.shellNames() == [name("SHELL_ONLY")])
    #expect(try vault.update(name("SHELL_ONLY"), value: secret("t")) == .keptOutOfApps)
    #expect(try session.value(of: name("SHELL_ONLY")) == nil)
  }

  @Test func onDemandKeysReachNoShell() throws {
    _ = try vault.add(name("EVERY_KEY"), value: secret("e"))
    _ = try vault.add(name("ASKED_KEY"), value: secret("a"), scope: .onDemand)
    #expect(try vault.shellNames() == [name("EVERY_KEY")])
    #expect(try vault.names() == [name("EVERY_KEY"), name("ASKED_KEY")])
  }

  @Test func changingTheScopeMovesTheKeyInAndOutOfTheSession() throws {
    _ = try vault.add(name("GH_TOKEN"), value: secret("ghp_one"))
    #expect(try vault.setScope(.onDemand, for: name("GH_TOKEN")) == .keptOutOfApps)
    #expect(try session.value(of: name("GH_TOKEN")) == nil)
    #expect(try vault.scope(of: name("GH_TOKEN")) == .onDemand)
    #expect(try vault.setScope(.everywhere, for: name("GH_TOKEN")) == .published)
    #expect(try session.value(of: name("GH_TOKEN")) == "ghp_one")
  }

  @Test func renameKeepsTheScope() throws {
    _ = try vault.add(name("OLD_KEY"), value: secret("v"), scope: .shells)
    #expect(try vault.rename(name("OLD_KEY"), to: name("NEW_KEY")) == .keptOutOfApps)
    #expect(try vault.scope(of: name("NEW_KEY")) == .shells)
    #expect(try session.value(of: name("NEW_KEY")) == nil)
  }

  @Test func publishAllWithdrawsKeysKeptOutOfApps() throws {
    _ = try vault.add(name("APP_KEY"), value: secret("a"))
    _ = try vault.add(name("SHELL_KEY"), value: secret("s"), scope: .shells)
    // Left behind by an earlier scope, or set by hand.
    session.values.withLock { $0["SHELL_KEY"] = "s" }
    #expect(try vault.status().map(\.needsPublish) == [false, true])
    let results = try vault.publishAll()
    #expect(results.map(\.outcome) == [.published, .keptOutOfApps])
    #expect(try session.value(of: name("SHELL_KEY")) == nil)
    #expect(try vault.status().map(\.needsPublish) == [false, false])
  }

  @Test func importAddsNewKeysAndKeepsExistingOnes() throws {
    _ = try vault.add(name("ALREADY"), value: secret("keynook"))
    let lines = Dotenv.parse(
      """
      NEW_ONE=one
      ALREADY=from-file
      export NEW_TWO='two'
      NEW_ONE=one-again
      lower_case=x
      HOME_DIR=$HOME
      """)
    let preview = try vault.importLines(lines, dryRun: true)
    #expect(preview.imported == [name("NEW_ONE"), name("NEW_TWO")])
    #expect(try vault.names() == [name("ALREADY")])

    let report = try vault.importLines(lines, scope: .shells)
    #expect(report.imported == [name("NEW_ONE"), name("NEW_TWO")])
    #expect(report.alreadyInKeynook == [name("ALREADY")])
    #expect(report.skipped.map(\.line) == [5, 6])
    #expect(try vault.value(of: name("NEW_ONE")) == secret("one-again"))
    #expect(try vault.value(of: name("ALREADY")) == secret("keynook"))
    #expect(try vault.scope(of: name("NEW_TWO")) == .shells)
    #expect(try session.value(of: name("NEW_ONE")) == nil)
  }

  @Test func importWithOnlyIgnoresEverythingElse() throws {
    let lines = Dotenv.parse(
      """
      alias ll='ls -l'
      export PATH="$HOME/bin:$PATH"
      export OPENAI_API_KEY="sk-test"
      export OTHER_TOKEN=other
      """)
    let report = try vault.importLines(lines, only: [name("OPENAI_API_KEY"), name("MISSING_KEY")])
    #expect(report.imported == [name("OPENAI_API_KEY")])
    #expect(report.skipped.isEmpty)
    #expect(report.notFound == [name("MISSING_KEY")])
    #expect(try vault.names() == [name("OPENAI_API_KEY")])
  }

  final class ChosenProfile: Sendable {
    let name = Mutex<String?>(nil)
  }

  /// A vault whose global profile is whatever `profile` holds.
  func profiled(_ profile: ChosenProfile) -> Vault {
    Vault(
      registry: vault.registry, store: store, session: session,
      profile: { profile.name.withLock { $0 }.flatMap { try? Profile($0) } },
      overrideLog: OverrideLog(directory: directory.url))
  }

  @Test func aGlobalProfileGivesAppsItsValuesUnderThePlainNames() throws {
    let profile = ChosenProfile()
    let vault = profiled(profile)
    _ = try vault.add(name("STRIPE_KEY"), value: secret("plain"))
    _ = try vault.add(name("STRIPE_KEY_PROD"), value: secret("live"), scope: .onDemand)
    _ = try vault.add(name("DB_URL_PROD"), value: secret("prod-db"), scope: .onDemand)
    _ = try vault.add(name("LOCAL_TOKEN"), value: secret("shell"), scope: .shells)
    _ = try vault.add(name("LOCAL_TOKEN_PROD"), value: secret("nope"), scope: .onDemand)
    #expect(try session.value(of: name("STRIPE_KEY")) == "plain")

    profile.name.withLock { $0 = "prod" }
    _ = try vault.publishAll()
    #expect(try session.value(of: name("STRIPE_KEY")) == "live")
    // A name with no key of its own gets one, and a variant stays out under its own name.
    #expect(try session.value(of: name("DB_URL")) == "prod-db")
    #expect(try session.value(of: name("STRIPE_KEY_PROD")) == nil)
    // A key kept out of apps stays out, whatever its profile key says.
    #expect(try session.value(of: name("LOCAL_TOKEN")) == nil)
    // The key list sees apps holding the profile's value as current.
    let stripe = try #require(try vault.status().first { $0.name == name("STRIPE_KEY") })
    #expect(stripe.session == .current && !stripe.needsPublish)

    // A change to the profile's key reaches apps at once.
    _ = try vault.update(name("STRIPE_KEY_PROD"), value: secret("live-2"))
    #expect(try session.value(of: name("STRIPE_KEY")) == "live-2")

    // Off again: the plain value comes back and a name only the profile filled goes.
    profile.name.withLock { $0 = nil }
    _ = try vault.publishAll()
    #expect(try session.value(of: name("STRIPE_KEY")) == "plain")
    #expect(try session.value(of: name("DB_URL")) == nil)
  }
}

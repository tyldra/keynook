import Foundation
import Synchronization

@testable import KeynookCore

/// A store kept in memory, with names that fail to read on demand.
final class MemoryStore: SecretStore {
  let items = Mutex<[String: SecretValue]>([:])
  let unreadable = Mutex<Set<String>>([])

  func value(for name: KeyName) throws -> SecretValue? {
    if unreadable.withLock({ $0.contains(name.rawValue) }) {
      throw KeynookError("locked")
    }
    return items.withLock { $0[name.rawValue] }
  }

  func setValue(_ value: SecretValue, for name: KeyName) throws {
    items.withLock { $0[name.rawValue] = value }
  }

  func removeValue(for name: KeyName) throws -> Bool {
    items.withLock { $0.removeValue(forKey: name.rawValue) != nil }
  }

  func storedNames() throws -> [String] {
    items.withLock { Array($0.keys) }
  }
}

final class MemorySession: SessionEnvironment {
  let values = Mutex<[String: String]>([:])

  func value(of name: KeyName) throws -> String? { values.withLock { $0[name.rawValue] } }

  func set(_ value: SecretValue, for name: KeyName) throws {
    values.withLock { $0[name.rawValue] = value.exposed }
  }

  func unset(_ name: KeyName) throws {
    _ = values.withLock { $0.removeValue(forKey: name.rawValue) }
  }
}

/// A temporary folder removed when the test ends.
final class TemporaryDirectory: Sendable {
  let url: URL

  init() throws {
    url = FileManager.default.temporaryDirectory.appending(
      path: "keynook-tests-\(UUID().uuidString)")
    try FileManager.default.createDirectory(at: url, withIntermediateDirectories: true)
  }

  deinit { try? FileManager.default.removeItem(at: url) }
}

func name(_ raw: String) -> KeyName { try! KeyName(raw) }
func secret(_ raw: String) -> SecretValue { try! SecretValue(raw) }

/// Runs a shell script and returns its stdout.
func runShell(_ shell: String, _ script: String) throws -> String {
  let result = try SystemCommandRunner().run(shell, ["-c", script], input: nil)
  guard result.status == 0 else {
    throw KeynookError("\(shell) exited \(result.status): \(result.stderrText)")
  }
  return result.stdoutText
}

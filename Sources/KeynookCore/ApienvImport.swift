/// Copies keys from apienv, the shell script Keynook replaces, which kept its names in a text
/// file and its values in Keychain items named `<prefix>.<NAME>`.
///
/// The import only reads apienv's data: its file and Keychain items stay as they were, so
/// apienv keeps working until it is removed.
public struct ApienvImport: Sendable {
  public let registry: Registry
  public let store: any SecretStore

  public init(registry: Registry, store: any SecretStore) {
    self.registry = registry
    self.store = store
  }

  public struct Report: Sendable, Equatable {
    public var imported: [KeyName] = []
    public var alreadyInKeynook: [KeyName] = []
    public var missing: [KeyName] = []
    public var failed: [Failure] = []
    public var problems: [Registry.Problem] = []
  }

  public struct Failure: Sendable, Equatable {
    public let name: KeyName
    public let error: KeynookError
  }

  public func run(into vault: Vault, dryRun: Bool) throws -> Report {
    let contents = try registry.load()
    var report = Report(problems: contents.problems)
    let existing = Set(try vault.names())
    for name in contents.names {
      if existing.contains(name) {
        report.alreadyInKeynook.append(name)
        continue
      }
      do {
        guard let value = try store.value(for: name) else {
          report.missing.append(name)
          continue
        }
        if !dryRun { _ = try vault.add(name, value: value) }
        report.imported.append(name)
      } catch {
        report.failed.append(Failure(name: name, error: .wrapping(error)))
      }
    }
    return report
  }
}

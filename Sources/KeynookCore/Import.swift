/// Copies keys from parsed `NAME=value` lines into a vault. It reads the lines it is given
/// and never changes the file they came from.
public struct ImportReport: Sendable, Equatable {
  /// A line that wasn't imported, and why. The reason never quotes a value.
  public struct Skipped: Sendable, Equatable {
    public let line: Int
    public let name: String?
    public let reason: String
  }

  public struct Failure: Sendable, Equatable {
    public let name: KeyName
    public let error: KeynookError
  }

  public var imported: [KeyName] = []
  public var alreadyInKeynook: [KeyName] = []
  /// Names asked for with `only` that no line sets.
  public var notFound: [KeyName] = []
  public var skipped: [Skipped] = []
  public var failed: [Failure] = []
}

extension Vault {
  /// Adds each assignment as a key with `scope`. When a name is set more than once, the last
  /// line wins, as in a shell. With `only`, other names and unreadable lines are ignored.
  /// A key that is already in Keynook keeps its value.
  public func importLines(
    _ lines: [Dotenv.Line], only: [KeyName]? = nil, scope: KeyScope = .everywhere,
    dryRun: Bool = false
  ) throws -> ImportReport {
    var report = ImportReport()
    let wanted = only.map { Set($0.map(\.rawValue)) }
    var latest: [String: (line: Int, value: String)] = [:]
    var order: [String] = []
    for line in lines {
      if let wanted, !wanted.contains(line.name ?? "") { continue }
      switch line.content {
      case .unreadable(let reason):
        report.skipped.append(.init(line: line.number, name: line.name, reason: reason))
      case .value(let value):
        guard let name = line.name else { continue }
        if latest[name] == nil { order.append(name) }
        latest[name] = (line.number, value)
      }
    }
    report.notFound = (only ?? []).filter { latest[$0.rawValue] == nil }

    let registered = Set(try names())
    for raw in order {
      guard let (number, text) = latest[raw] else { continue }
      let name: KeyName
      let value: SecretValue
      do {
        name = try KeyName(raw)
      } catch {
        report.skipped.append(.init(line: number, name: raw, reason: error.description))
        continue
      }
      do {
        value = try SecretValue(text)
      } catch {
        report.skipped.append(.init(line: number, name: raw, reason: error.description))
        continue
      }
      if registered.contains(name) {
        report.alreadyInKeynook.append(name)
        continue
      }
      if dryRun {
        report.imported.append(name)
        continue
      }
      do {
        if case .failed(let error) = try add(name, value: value, scope: scope) {
          report.failed.append(.init(name: name, error: error))
        }
        report.imported.append(name)
      } catch {
        report.failed.append(.init(name: name, error: .wrapping(error)))
      }
    }
    report.skipped.sort { $0.line < $1.line }
    return report
  }
}

public import Foundation

/// The keys Keynook manages, one per line in `~/.config/keynook/keys`: a name, then its scope
/// when that isn't `everywhere`.
///
/// The Keychain holds the values; this file says which names are Keynook's, where each one
/// goes, and keeps their order. Every change goes through `update`, which holds a lock so two Keynook processes
/// can't lose each other's edits.
public struct Registry: Sendable {
  /// One key and where it goes.
  public struct Entry: Sendable, Equatable {
    public var name: KeyName
    public var scope: KeyScope

    public init(_ name: KeyName, scope: KeyScope = .everywhere) {
      self.name = name
      self.scope = scope
    }
  }

  public struct Contents: Sendable, Equatable {
    public var entries: [Entry]
    public var problems: [Problem]

    public var names: [KeyName] { entries.map(\.name) }
  }

  /// A line Keynook can't read as a key name and scope.
  public struct Problem: Sendable, Equatable, CustomStringConvertible {
    public let line: Int
    public let reason: String

    public var description: String { "line \(line): \(reason)" }
  }

  public let file: URL

  public init(file: URL) {
    self.file = file
  }

  public func load() throws -> Contents {
    let text: String
    do {
      text = try String(contentsOf: file, encoding: .utf8)
    } catch let error as CocoaError where error.code == .fileReadNoSuchFile {
      return Contents(entries: [], problems: [])
    } catch {
      throw KeynookError(
        "Couldn't read \(file.path(percentEncoded: false)): \(error.localizedDescription)")
    }
    return Self.parse(text)
  }

  /// Applies `change` to the entries under an exclusive lock and saves the result.
  @discardableResult
  public func update<Output>(_ change: (inout [Entry]) throws -> Output) throws -> Output {
    let directory = file.deletingLastPathComponent()
    do {
      try FileManager.default.createDirectory(
        at: directory, withIntermediateDirectories: true,
        attributes: [.posixPermissions: 0o700])
    } catch {
      throw KeynookError(
        "Couldn't create \(directory.path(percentEncoded: false)): \(error.localizedDescription)")
    }
    let lockPath = directory.appending(path: ".\(file.lastPathComponent).lock").path(
      percentEncoded: false)
    // SAFETY: open copies the path string for the call; the descriptor is closed by the defer.
    let lock = unsafe open(lockPath, O_CREAT | O_RDWR | O_CLOEXEC, 0o600)
    guard lock >= 0 else { throw KeynookError("Couldn't open \(lockPath): \(Self.lastErrno)") }
    defer { close(lock) }
    guard flock(lock, LOCK_EX) == 0 else {
      throw KeynookError("Couldn't lock \(lockPath): \(Self.lastErrno)")
    }

    var contents = try load()
    guard contents.problems.isEmpty else {
      let lines = contents.problems.map(\.description).joined(separator: "; ")
      throw KeynookError(
        "\(file.path(percentEncoded: false)) has lines Keynook can't read (\(lines)).",
        hint: "Fix or delete those lines, then try again.")
    }
    let before = contents.entries
    let output = try change(&contents.entries)
    if contents.entries != before {
      do {
        try Data(Self.render(contents.entries).utf8).write(to: file, options: .atomic)
        try FileManager.default.setAttributes(
          [.posixPermissions: 0o600], ofItemAtPath: file.path(percentEncoded: false))
      } catch {
        throw KeynookError(
          "Couldn't save \(file.path(percentEncoded: false)): \(error.localizedDescription)")
      }
    }
    return output
  }

  static func parse(_ text: String) -> Contents {
    var entries: [Entry] = []
    var problems: [Problem] = []
    let lines = text.split(separator: "\n", omittingEmptySubsequences: false)
    for (index, rawLine) in lines.enumerated() {
      let line = rawLine.trimmingCharacters(in: .whitespaces)
      if line.isEmpty || line.hasPrefix("#") { continue }
      let fields = line.split(whereSeparator: { $0 == " " || $0 == "\t" }).map(String.init)
      let name: KeyName
      do {
        name = try KeyName(fields[0])
      } catch {
        problems.append(Problem(line: index + 1, reason: error.description))
        continue
      }
      var scope = KeyScope.everywhere
      if fields.count > 2 {
        problems.append(Problem(line: index + 1, reason: "expected a name and at most a scope"))
        continue
      }
      if fields.count == 2 {
        guard let parsed = KeyScope(rawValue: fields[1]) else {
          let known = KeyScope.allCases.map(\.rawValue).joined(separator: ", ")
          problems.append(
            Problem(line: index + 1, reason: "\(fields[1]) isn't a scope; use one of \(known)"))
          continue
        }
        scope = parsed
      }
      if !entries.contains(where: { $0.name == name }) { entries.append(Entry(name, scope: scope)) }
    }
    return Contents(entries: entries, problems: problems)
  }

  static func render(_ entries: [Entry]) -> String {
    let header = """
      # Keynook keys, one per line: a name, then its scope (shells or on-demand) when it
      # doesn't go everywhere. The values live in the macOS Keychain.
      # Change this list with keynook add, scope, rename and remove; comments here aren't kept.

      """
    return header
      + entries.map { entry in
        entry.scope == .everywhere
          ? "\(entry.name.rawValue)\n" : "\(entry.name.rawValue) \(entry.scope.rawValue)\n"
      }.joined()
  }

  private static var lastErrno: String { lastSystemErrorMessage }
}

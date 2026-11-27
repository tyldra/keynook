public import Foundation

/// The list of key names Keynook manages, one per line, in `~/.config/keynook/keys`.
///
/// The Keychain holds the values; this file says which names are Keynook's and keeps their
/// order. Every change goes through `update`, which holds a lock so two Keynook processes
/// can't lose each other's edits.
public struct Registry: Sendable {
  public struct Contents: Sendable, Equatable {
    public var names: [KeyName]
    public var problems: [Problem]
  }

  /// A line Keynook can't read as a key name.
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
      return Contents(names: [], problems: [])
    } catch {
      throw KeynookError(
        "Couldn't read \(file.path(percentEncoded: false)): \(error.localizedDescription)")
    }
    return Self.parse(text)
  }

  /// Applies `change` to the names under an exclusive lock and saves the result.
  @discardableResult
  public func update<Output>(_ change: (inout [KeyName]) throws -> Output) throws -> Output {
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
    let before = contents.names
    let output = try change(&contents.names)
    if contents.names != before {
      do {
        try Data(Self.render(contents.names).utf8).write(to: file, options: .atomic)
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
    var names: [KeyName] = []
    var problems: [Problem] = []
    let lines = text.split(separator: "\n", omittingEmptySubsequences: false)
    for (index, rawLine) in lines.enumerated() {
      let line = rawLine.trimmingCharacters(in: .whitespaces)
      if line.isEmpty || line.hasPrefix("#") { continue }
      do {
        let name = try KeyName(line)
        if !names.contains(name) { names.append(name) }
      } catch {
        problems.append(Problem(line: index + 1, reason: error.description))
      }
    }
    return Contents(names: names, problems: problems)
  }

  static func render(_ names: [KeyName]) -> String {
    let header = """
      # Keynook key names, one per line. The values live in the macOS Keychain.
      # Change this list with keynook add, rename and remove; comments here aren't kept.

      """
    return header + names.map { "\($0.rawValue)\n" }.joined()
  }

  private static var lastErrno: String { lastSystemErrorMessage }
}

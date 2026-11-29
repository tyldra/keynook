import CryptoKit
public import Foundation

/// A set of values for the same names, such as dev or prod. A key stored as `NAME_PROD` is the
/// prod value of `NAME`, so a program reads `NAME` whichever profile is on.
public struct Profile: Hashable, Sendable, CustomStringConvertible {
  public let name: String

  /// Letters and digits, starting with a letter; read in lowercase.
  public init(_ raw: String) throws {
    let lower = raw.lowercased()
    guard let first = lower.unicodeScalars.first, ("a"..."z").contains(first),
      lower.unicodeScalars.allSatisfy({ ("a"..."z").contains($0) || ("0"..."9").contains($0) })
    else {
      throw KeynookError(
        "\"\(raw)\" isn't a profile name. Use letters and digits, starting with a letter, like dev or prod."
      )
    }
    name = lower
  }

  private init(trusted name: String) { self.name = name }

  /// The profile a project uses when its file names none and nobody chose one.
  public static let dev = Profile(trusted: "dev")
  /// The other profile the screen offers when a project names none.
  public static let prod = Profile(trusted: "prod")

  public var description: String { name }

  /// What ends this profile's keys: `_PROD`.
  public var suffix: String { "_" + name.uppercased() }

  /// `NAME_PROD` for `NAME`.
  public func variant(of name: KeyName) -> KeyName? { try? KeyName(name.rawValue + suffix) }

  /// `NAME` for `NAME_PROD`; nil for a key that doesn't end in this profile's suffix.
  public func base(of key: KeyName) -> KeyName? {
    guard key.rawValue.hasSuffix(suffix) else { return nil }
    return try? KeyName(String(key.rawValue.dropLast(suffix.count)))
  }
}

/// A project's `.keynook` file: the names its programs read, never their values, so it can be
/// committed.
///
///     # Names this project reads.
///     STRIPE_SECRET_KEY
///     DATABASE_URL
///
///     [dev]
///     [prod]
///     DATABASE_URL = NEON_PROD_URL
///
/// Names before the first `[profile]` line apply to every profile. Under a profile, `NAME = KEY`
/// fills a name from a key that doesn't follow the `NAME_PROFILE` pattern, and a bare `NAME` is
/// one only that profile reads. The first profile is the default.
public struct ProjectFile: Sendable, Equatable {
  public static let fileName = ".keynook"

  /// A name one profile reads, and the key that fills it when it isn't `NAME_PROFILE` or `NAME`.
  public struct Line: Sendable, Equatable {
    public let variable: KeyName
    public let key: KeyName?
  }

  public var names: [KeyName] = []
  public var profiles: [Profile] = []
  public var lines: [Profile: [Line]] = [:]

  public init() {}

  public var defaultProfile: Profile { profiles.first ?? .dev }

  public static func parse(_ text: String) throws -> ProjectFile {
    var file = ProjectFile()
    var current: Profile?
    for (index, raw) in text.split(separator: "\n", omittingEmptySubsequences: false).enumerated() {
      let number = index + 1
      var line = Substring(raw)
      if let hash = line.firstIndex(of: "#") { line = line[..<hash] }
      let text = line.trimmingCharacters(in: .whitespacesAndNewlines)
      guard !text.isEmpty else { continue }
      func problem(_ message: String) -> KeynookError { KeynookError("Line \(number): \(message)") }
      if text.hasPrefix("[") {
        guard text.hasSuffix("]"), text.count > 2 else {
          throw problem("a profile line looks like [dev].")
        }
        let profile: Profile
        do {
          profile = try Profile(
            String(text.dropFirst().dropLast()).trimmingCharacters(in: .whitespaces))
        } catch {
          throw problem(KeynookError.wrapping(error).message)
        }
        guard !file.profiles.contains(profile) else {
          throw problem("[\(profile)] is already a profile above.")
        }
        file.profiles.append(profile)
        file.lines[profile] = []
        current = profile
        continue
      }
      let parts = text.split(separator: "=", maxSplits: 1, omittingEmptySubsequences: false)
      func name(_ part: Substring) throws -> KeyName {
        do {
          return try KeyName(part.trimmingCharacters(in: .whitespaces))
        } catch {
          throw problem(error.description)
        }
      }
      let variable = try name(parts[0])
      let key = parts.count == 2 ? try name(parts[1]) : nil
      if let current {
        guard !(file.lines[current] ?? []).contains(where: { $0.variable == variable }) else {
          throw problem("\(variable) is already in [\(current)].")
        }
        file.lines[current, default: []].append(Line(variable: variable, key: key))
      } else {
        guard key == nil else {
          throw problem(
            "NAME = KEY goes under a profile, like [prod], since each profile fills NAME from its own key."
          )
        }
        guard !file.names.contains(variable) else { throw problem("\(variable) is listed twice.") }
        file.names.append(variable)
      }
    }
    return file
  }

  /// A new file listing `names`, with a profile section for each of `profiles`.
  public static func starter(names: [KeyName], profiles: [Profile]) -> String {
    var text = """
      # Keynook project file: the key names this project reads, never their values. Commit it.
      # With a profile on, such as prod, NAME_PROD fills NAME when you have one, else NAME does.
      # Run keynook project to see what each name gets, and keynook profile prod to switch.

      """
    text += names.map { $0.rawValue + "\n" }.joined()
    if names.isEmpty { text += "# OPENAI_API_KEY\n" }
    text += "\n"
    if profiles.isEmpty {
      text += """
        # Profiles; the first is the default. NAME = KEY fills a name from another key:
        # [dev]
        # [prod]
        # DATABASE_URL = NEON_PROD_URL

        """
    } else {
      text +=
        "# The first profile is the default. NAME = KEY under one fills a name from another key.\n"
      text += profiles.map { "[\($0)]\n" }.joined(separator: "\n")
    }
    return text
  }
}

/// Which key fills each name for one profile.
public struct Resolution: Sendable, Equatable {
  public struct Entry: Sendable, Equatable {
    public enum Source: Sendable, Equatable {
      /// `NAME_PROFILE`.
      case variant
      /// `NAME` itself.
      case same
      /// A `NAME = KEY` line in the profile's section.
      case line
    }
    public let variable: KeyName
    /// Nil when Keynook has no key for it.
    public let key: KeyName?
    public let source: Source
    /// What to add for it: the key the line names, or `NAME_PROFILE`.
    public let wanted: KeyName
  }

  public let profile: Profile
  public let entries: [Entry]

  /// Every key named `NAME_PROFILE` fills `NAME`. The project's names come next: from their
  /// line in the profile's section, else `NAME_PROFILE`, else `NAME`.
  public init(profile: Profile, project: ProjectFile?, registered: [KeyName]) {
    self.profile = profile
    let known = Set(registered)
    var entries: [Entry] = []
    func put(_ entry: Entry) {
      entries.removeAll { $0.variable == entry.variable }
      entries.append(entry)
    }
    for key in registered.sorted() {
      if let base = profile.base(of: key) {
        put(Entry(variable: base, key: key, source: .variant, wanted: key))
      }
    }
    if let project {
      let lines = project.lines[profile] ?? []
      var variables = project.names
      for line in lines where !variables.contains(line.variable) { variables.append(line.variable) }
      for variable in variables {
        let variant = profile.variant(of: variable)
        if let line = lines.first(where: { $0.variable == variable }), let key = line.key {
          put(
            Entry(
              variable: variable, key: known.contains(key) ? key : nil, source: .line, wanted: key))
        } else if let variant, known.contains(variant) {
          put(Entry(variable: variable, key: variant, source: .variant, wanted: variant))
        } else {
          put(
            Entry(
              variable: variable, key: known.contains(variable) ? variable : nil, source: .same,
              wanted: variant ?? variable))
        }
      }
    }
    self.entries = entries
  }
}

/// A `.keynook` file found on disk, with the bytes it held when read.
public struct Project: Sendable, Equatable {
  public let file: URL
  public let contents: Data

  public var directory: URL { file.deletingLastPathComponent() }

  /// SHA-256 of the contents, which an allowed project must still match.
  public var digest: String {
    SHA256.hash(data: contents).map { ($0 < 16 ? "0" : "") + String($0, radix: 16) }.joined()
  }

  public func parsed() throws -> ProjectFile {
    guard let text = String(data: contents, encoding: .utf8) else {
      throw KeynookError("\(file.path(percentEncoded: false)) isn't UTF-8 text.")
    }
    do {
      return try ProjectFile.parse(text)
    } catch {
      let error = KeynookError.wrapping(error)
      throw KeynookError("\(file.path(percentEncoded: false)), \(error.message)", hint: error.hint)
    }
  }

  /// The `.keynook` in `directory` or the nearest folder above it.
  public static func find(from directory: URL) -> Project? {
    var path = directory.standardizedFileURL.path(percentEncoded: false)
    while path.count > 1 && path.hasSuffix("/") { path.removeLast() }
    while true {
      let candidate = (path == "/" ? "" : path) + "/" + ProjectFile.fileName
      // A folder named .keynook has no contents to read, so it doesn't count.
      if let data = FileManager.default.contents(atPath: candidate) {
        return Project(file: URL(filePath: candidate), contents: data)
      }
      guard path != "/", !path.isEmpty else { return nil }
      path = (path as NSString).deletingLastPathComponent
    }
  }
}

/// The project files the person allowed: the contents they allowed, by path, and the profile
/// they chose for each. A project loads only while its file still matches, so a cloned
/// repository can't ask for keys by itself.
public struct ProjectTrust: Sendable {
  public struct Record: Codable, Sendable, Equatable {
    public var digest: String
    public var profile: String?
  }

  public enum Status: Sendable, Equatable {
    case allowed(Record)
    /// Allowed once, but the file changed since.
    case changed
    case notAllowed
  }

  public let file: URL

  public init(directory: URL) {
    file = directory.appending(path: "projects.json")
  }

  public func load() -> [String: Record] {
    guard let data = try? Data(contentsOf: file),
      let records = try? JSONDecoder().decode([String: Record].self, from: data)
    else { return [:] }
    return records
  }

  public func status(of project: Project) -> Status {
    guard let record = load()[Self.key(project)] else { return .notAllowed }
    return record.digest == project.digest ? .allowed(record) : .changed
  }

  /// Allows the file as it is now, keeping the profile chosen before.
  public func allow(_ project: Project) throws {
    try change { records in
      let key = Self.key(project)
      records[key] = Record(digest: project.digest, profile: records[key]?.profile)
    }
  }

  public func deny(_ project: Project) throws {
    try change { $0[Self.key(project)] = nil }
  }

  /// Chooses the profile for an allowed project; nil goes back to the file's default.
  public func choose(_ profile: Profile?, for project: Project) throws {
    try change { records in
      let key = Self.key(project)
      records[key] = Record(digest: records[key]?.digest ?? "", profile: profile?.name)
    }
  }

  private static func key(_ project: Project) -> String {
    project.file.standardizedFileURL.path(percentEncoded: false)
  }

  private func change(_ edit: (inout [String: Record]) -> Void) throws {
    var records = load()
    edit(&records)
    let encoder = JSONEncoder()
    encoder.outputFormatting = [.prettyPrinted, .sortedKeys]
    do {
      try makePrivateDirectory(file.deletingLastPathComponent())
      try encoder.encode(records).write(to: file, options: [.atomic])
      try FileManager.default.setAttributes(
        [.posixPermissions: 0o600], ofItemAtPath: file.path(percentEncoded: false))
    } catch {
      throw KeynookError("Couldn't save the allowed projects: \(error.localizedDescription)")
    }
  }
}

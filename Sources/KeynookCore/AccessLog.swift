public import Foundation

/// One time Keynook gave out key values, and the programs that asked. It never holds a value.
public struct AccessRecord: Codable, Sendable, Equatable {
  /// How the values left Keynook.
  public enum Action: String, Codable, Sendable {
    /// Printed by `keynook get`.
    case get
    /// Put on the clipboard, by `keynook copy` or the screen.
    case copy
    /// Passed to a command by `keynook run`.
    case run
    /// Written by `keynook env`, which is also how shells load keys.
    case env
    /// Given to the login session, so apps opened afterwards get them.
    case publish
  }

  public var time: Date
  public var action: Action
  public var keys: [String]
  /// For `run`: the program the keys went to. Only its name, never its arguments.
  public var command: String?
  /// The program that started Keynook, then the one that started it, and so on.
  public var askedBy: [Program]

  public init(
    time: Date, action: Action, keys: [KeyName], command: String? = nil, askedBy: [Program]
  ) {
    self.time = time
    self.action = action
    self.keys = keys.map(\.rawValue)
    self.command = command
    self.askedBy = askedBy
  }
}

extension AccessRecord {
  /// The keys, shortened past two: "A_KEY", "A_KEY and B_KEY", "A_KEY and 4 more".
  public var keysSummary: String {
    switch keys.count {
    case 0: "no keys"
    case 1: keys[0]
    case 2: "\(keys[0]) and \(keys[1])"
    default: "\(keys[0]) and \(keys.count - 1) more"
    }
  }

  /// What happened, with the command for `run`: "copy", "run → deploy.sh".
  public var actionSummary: String {
    guard let command else { return action.rawValue }
    return "\(action.rawValue) → \(command)"
  }

  /// The programs that asked, nearest first: "zsh ← login ← Terminal".
  public var askedBySummary: String {
    askedBy.isEmpty ? "unknown" : askedBy.map(\.name).joined(separator: " ← ")
  }
}

/// A running program, by the path of its executable.
public struct Program: Codable, Sendable, Equatable {
  public var path: String

  public init(path: String) { self.path = path }

  /// What a person calls it: an app by its name ("Terminal"), anything else by its file
  /// name, and the app it ships inside after it: "Python (Xcode)", "git (Xcode)",
  /// "Code Helper (Visual Studio Code)".
  public var name: String {
    let components = path.split(separator: "/").map(String.init)
    let apps = components.indices.filter { components[$0].hasSuffix(".app") }
    var own = components.last ?? path
    // An app's main executable is App.app/Contents/MacOS/name: call it by the app.
    if let inner = apps.last, components.count == inner + 4, components[inner + 1] == "Contents",
      components[inner + 2] == "MacOS"
    {
      own = String(components[inner].dropLast(4))
    }
    guard let outer = apps.first else { return own }
    let app = String(components[outer].dropLast(4))
    return app == own ? own : "\(own) (\(app))"
  }
}

/// A private file of `AccessRecord`s, one JSON object per line, oldest first. It keeps
/// about the last `limit` bytes: past that the file moves to `access.log.1`, replacing the
/// one before.
public struct AccessLog: Sendable {
  public let file: URL
  public let limit: Int

  public init(directory: URL, limit: Int = 512 * 1024) {
    file = directory.appending(path: "access.log")
    self.limit = limit
  }

  var previous: URL { file.deletingLastPathComponent().appending(path: "access.log.1") }

  public func record(_ record: AccessRecord) throws {
    let encoder = Self.encoder()
    encoder.outputFormatting = [.sortedKeys, .withoutEscapingSlashes]
    // A newline first as well, so a line left cut short by a crash or a full disk can't run
    // into this one; reading skips the empty lines this leaves.
    var line = Data([UInt8(ascii: "\n")])
    line.append(try encoder.encode(record))
    line.append(UInt8(ascii: "\n"))
    let fileManager = FileManager.default
    let directory = file.deletingLastPathComponent()
    let path = file.path(percentEncoded: false)
    do {
      if !fileManager.fileExists(atPath: directory.path(percentEncoded: false)) {
        try fileManager.createDirectory(
          at: directory, withIntermediateDirectories: true,
          attributes: [.posixPermissions: 0o700])
      }
      if let size = try? fileManager.attributesOfItem(atPath: path)[.size] as? Int, size >= limit {
        // Another keynook may move it first; either way the old lines end up in one place.
        _ = try? fileManager.removeItem(at: previous)
        try? fileManager.moveItem(at: file, to: previous)
      }
    } catch {
      throw KeynookError("Couldn't write the access log: \(error.localizedDescription)")
    }
    // O_APPEND puts each whole line at the end, even with several keynooks writing at once.
    // SAFETY: open gets a NUL-terminated copy of the path for the call.
    let descriptor = unsafe open(path, O_WRONLY | O_APPEND | O_CREAT | O_CLOEXEC, 0o600)
    guard descriptor >= 0 else {
      throw KeynookError("Couldn't write the access log: \(lastSystemErrorMessage)")
    }
    defer { close(descriptor) }
    // SAFETY: write reads exactly the line's own bytes.
    let written = unsafe line.withUnsafeBytes { unsafe write(descriptor, $0.baseAddress, $0.count) }
    guard written == line.count else {
      throw KeynookError("Couldn't write the access log: \(lastSystemErrorMessage)")
    }
  }

  /// Every record kept, oldest first. Lines that aren't records, such as a line cut short by
  /// a full disk, are skipped.
  public func records() throws -> [AccessRecord] {
    let decoder = JSONDecoder()
    decoder.dateDecodingStrategy = .custom { decoder in
      let text = try decoder.singleValueContainer().decode(String.self)
      // Times to the millisecond; the first logs had whole seconds.
      if let date = try? Date(text, strategy: Self.preciseTime) { return date }
      return try Date(text, strategy: .iso8601)
    }
    var records: [AccessRecord] = []
    for url in [previous, file] {
      let data: Data
      do {
        data = try Data(contentsOf: url)
      } catch CocoaError.fileReadNoSuchFile {
        continue
      } catch {
        throw KeynookError("Couldn't read the access log: \(error.localizedDescription)")
      }
      for line in data.split(separator: UInt8(ascii: "\n")) {
        if let record = try? decoder.decode(AccessRecord.self, from: line) {
          records.append(record)
        }
      }
    }
    return records
  }

  /// Times to the millisecond, so records within one second still sort.
  static let preciseTime = Date.ISO8601FormatStyle(includingFractionalSeconds: true)

  /// The encoder for records, in the log and in `keynook log --json`.
  public static func encoder() -> JSONEncoder {
    let encoder = JSONEncoder()
    encoder.dateEncodingStrategy = .custom { date, encoder in
      var container = encoder.singleValueContainer()
      try container.encode(date.formatted(preciseTime))
    }
    return encoder
  }

  /// Deletes every record.
  public func clear() throws {
    for url in [file, previous] {
      do {
        try FileManager.default.removeItem(at: url)
      } catch CocoaError.fileNoSuchFile {
        continue
      } catch {
        throw KeynookError("Couldn't clear the access log: \(error.localizedDescription)")
      }
    }
  }
}

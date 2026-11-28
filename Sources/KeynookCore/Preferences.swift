public import Foundation

/// Choices people make in Settings that aren't kept elsewhere, in `preferences.json` next to
/// the registry. The login agent and automatic updates have their own homes.
public struct Preferences: Codable, Equatable, Sendable {
  /// The clipboard timers Settings offers, in seconds.
  public static let clipboardChoices = [15, 30, 45, 90]

  /// Seconds until a copied value is cleared from the clipboard.
  public var clipboardSeconds: Int
  /// The full-screen view offered to connect terminals and apps, once.
  public var setupOffered: Bool

  public init(clipboardSeconds: Int = 45, setupOffered: Bool = false) {
    self.clipboardSeconds = clipboardSeconds
    self.setupOffered = setupOffered
  }

  public init(from decoder: any Decoder) throws {
    let values = try decoder.container(keyedBy: CodingKeys.self)
    let seconds = try values.decodeIfPresent(Int.self, forKey: .clipboardSeconds) ?? 45
    // A hand-edited file can't turn the timer off or make it absurd.
    clipboardSeconds = min(max(seconds, 5), 600)
    setupOffered = try values.decodeIfPresent(Bool.self, forKey: .setupOffered) ?? false
  }
}

/// Reads and writes `Preferences`.
public struct PreferenceStore: Sendable {
  public let file: URL

  public init(directory: URL) {
    file = directory.appending(path: "preferences.json")
  }

  /// The saved preferences; a missing or unreadable file gives the defaults.
  public func load() -> Preferences {
    guard let data = try? Data(contentsOf: file),
      let preferences = try? JSONDecoder().decode(Preferences.self, from: data)
    else { return Preferences() }
    return preferences
  }

  public func save(_ preferences: Preferences) throws {
    let encoder = JSONEncoder()
    encoder.outputFormatting = [.prettyPrinted, .sortedKeys]
    do {
      try makePrivateDirectory(file.deletingLastPathComponent())
      try encoder.encode(preferences).write(to: file, options: [.atomic])
      try FileManager.default.setAttributes(
        [.posixPermissions: 0o600], ofItemAtPath: file.path(percentEncoded: false))
    } catch {
      throw KeynookError("Couldn't save the settings: \(error.localizedDescription)")
    }
  }
}

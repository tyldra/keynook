import CryptoKit
public import Foundation

/// What the maintainers can change in Keynook without a release: messages shown after commands
/// and in the full-screen view, feature flags and tunable values. It is read from a signed file in
/// the repository (`feed/app.json`), and only text and commands to show travel in it; nothing in
/// it runs. A file whose signature doesn't check out is ignored.
public struct RemoteConfig: Codable, Equatable, Sendable {
  public var items: [Item]
  /// Features shipped switched off, or to switch off: name to state.
  public var flags: [String: Flag]?
  /// Numbers Keynook reads instead of a built-in default: name to value.
  public var values: [String: Value]?

  public static let empty = RemoteConfig(items: [])

  public init(items: [Item], flags: [String: Flag]? = nil, values: [String: Value]? = nil) {
    self.items = items
    self.flags = flags
    self.values = values
  }

  /// A message.
  public struct Item: Codable, Equatable, Sendable, Identifiable {
    public enum Placement: String, Codable, Sendable {
      /// After a command typed in a terminal, and in the full-screen view's status line.
      case prompt
      /// Only in the full-screen view's status line.
      case banner
    }

    public enum Dismissal: String, Codable, Sendable {
      /// Shown again a day later, while its conditions hold.
      case later
      /// Shown once.
      case done
    }

    public var id: String
    public var placement: Placement
    public var title: String
    public var body: String
    /// Shown indented under the message, to copy into a terminal.
    public var commands: [String]?
    public var link: URL?
    public var dismissal: Dismissal?
    public var when: Conditions?
    /// Not shown after this moment.
    public var until: Date?

    public init(
      id: String, placement: Placement, title: String, body: String, commands: [String]? = nil,
      link: URL? = nil, dismissal: Dismissal? = nil, when: Conditions? = nil, until: Date? = nil
    ) {
      self.id = id
      self.placement = placement
      self.title = title
      self.body = body
      self.commands = commands
      self.link = link
      self.dismissal = dismissal
      self.when = when
      self.until = until
    }

    /// The link, when it is a web page; anything else is never shown.
    public var webLink: URL? { link?.scheme == "https" ? link : nil }

    public func applies(to context: Context) -> Bool {
      if let until, context.now >= until { return false }
      return when?.hold(for: context) ?? true
    }

    /// Title, text, commands and link, for a terminal.
    public var lines: [String] {
      var lines = ["\(title). \(body)"]
      lines += (commands ?? []).map { "  " + $0 }
      if let webLink { lines.append("  " + webLink.absoluteString) }
      return lines
    }
  }

  /// Who sees an item or gets a flag. Every condition given must hold.
  public struct Conditions: Codable, Equatable, Sendable {
    /// Only below this version.
    public var below: String?
    /// Only from this version on.
    public var atLeast: String?
    /// Only while this Homebrew tap is tapped, like "tyldra/tools".
    public var tapped: String?
    /// Only when Homebrew installed this copy from this tap.
    public var installedFrom: String?
    /// Only when Keynook was installed with Homebrew (true) or by hand (false).
    public var homebrew: Bool?

    public init(
      below: String? = nil, atLeast: String? = nil, tapped: String? = nil,
      installedFrom: String? = nil, homebrew: Bool? = nil
    ) {
      self.below = below
      self.atLeast = atLeast
      self.tapped = tapped
      self.installedFrom = installedFrom
      self.homebrew = homebrew
    }

    public func hold(for context: Context) -> Bool {
      if let below, !Release.isNewer(below, than: context.version) { return false }
      if let atLeast, Release.isNewer(atLeast, than: context.version) { return false }
      if let tapped, !context.taps.contains(tapped) { return false }
      if let installedFrom, installedFrom != context.installedFrom { return false }
      if let homebrew, homebrew != context.homebrew { return false }
      return true
    }
  }

  public struct Flag: Codable, Equatable, Sendable {
    public var on: Bool
    public var when: Conditions?
    public init(on: Bool, when: Conditions? = nil) {
      self.on = on
      self.when = when
    }
  }

  public struct Value: Codable, Equatable, Sendable {
    public var number: Double
    public var when: Conditions?
    public init(number: Double, when: Conditions? = nil) {
      self.number = number
      self.when = when
    }
  }

  /// What the conditions are checked against.
  public struct Context: Equatable, Sendable {
    public var version: String
    public var taps: Set<String>
    /// The tap Homebrew installed this copy from; nil when it didn't.
    public var installedFrom: String?
    public var homebrew: Bool
    public var now: Date

    public init(
      version: String, taps: Set<String>, installedFrom: String?, homebrew: Bool, now: Date
    ) {
      self.version = version
      self.taps = taps
      self.installedFrom = installedFrom
      self.homebrew = homebrew
      self.now = now
    }

    /// This Mac, for the copy of keynook at `executable`.
    public static func current(version: String, executable: URL, now: Date = Date()) -> Context {
      let installation = Installation.of(executable: executable)
      var from: String?
      var homebrew = false
      var taps: Set<String> = []
      if case .homebrew(let brew) = installation {
        homebrew = true
        // <prefix>/bin/brew
        let prefix = URL(filePath: brew).deletingLastPathComponent().deletingLastPathComponent()
        taps = RemoteConfigFeed.installedTaps(prefix: prefix)
        // <prefix>/Cellar/keynook/<version>/bin/keynook -> <prefix>/Cellar/keynook/<version>
        let keg = executable.resolvingSymlinksInPath().deletingLastPathComponent()
          .deletingLastPathComponent()
        if let data = try? Data(contentsOf: keg.appending(path: "INSTALL_RECEIPT.json")) {
          from = RemoteConfigFeed.tap(inReceipt: data)
        }
      }
      return Context(
        version: version, taps: taps, installedFrom: from, homebrew: homebrew, now: now)
    }
  }

  public func items(for context: Context, placement: Item.Placement? = nil) -> [Item] {
    items.filter { (placement == nil || $0.placement == placement) && $0.applies(to: context) }
  }

  public func flag(_ name: String, default fallback: Bool, context: Context) -> Bool {
    guard let flag = flags?[name], flag.when?.hold(for: context) ?? true else { return fallback }
    return flag.on
  }

  public func value(_ name: String, default fallback: Double, context: Context) -> Double {
    guard let value = values?[name], value.when?.hold(for: context) ?? true else {
      return fallback
    }
    return value.number
  }
}

/// Where the file lives, how its signature is checked, and the copy kept on disk.
public enum RemoteConfigFeed {
  public static let url = URL(
    string: "https://raw.githubusercontent.com/tyldra/keynook/main/feed/app.json")!
  public static let signatureURL = URL(
    string: "https://raw.githubusercontent.com/tyldra/keynook/main/feed/app.json.sig")!
  /// The Ed25519 key the file is signed with, raw and base64. Its private half stays in the
  /// maintainer's login Keychain (scripts/remote-config.swift).
  public static let publicKey = "jusA1wLM8uN1Z3bAOo5xEKMrNEuS3vtEXqr9LCXBih0="

  /// The file's contents when `signature` (base64 text) is `key`'s signature of exactly these
  /// bytes; nil otherwise.
  public static func verify(_ data: Data, signature: Data, key: String = publicKey)
    -> RemoteConfig?
  {
    guard let keyData = Data(base64Encoded: key),
      let publicKey = try? Curve25519.Signing.PublicKey(rawRepresentation: keyData),
      let text = String(data: signature, encoding: .utf8),
      let signatureData = Data(
        base64Encoded: text.trimmingCharacters(in: .whitespacesAndNewlines)),
      publicKey.isValidSignature(signatureData, for: data)
    else { return nil }
    let decoder = JSONDecoder()
    decoder.dateDecodingStrategy = .iso8601
    return try? decoder.decode(RemoteConfig.self, from: data)
  }

  /// The last copy whose signature checked out, checked again since the file could have changed.
  public static func cached(in directory: URL) -> RemoteConfig? {
    let folder = directory.appending(path: "remote")
    guard let data = try? Data(contentsOf: folder.appending(path: "app.json")),
      let signature = try? Data(contentsOf: folder.appending(path: "app.json.sig"))
    else { return nil }
    return verify(data, signature: signature)
  }

  /// Keeps a verified copy, readable only by its owner.
  public static func save(_ data: Data, signature: Data, in directory: URL) throws {
    let folder = directory.appending(path: "remote")
    try makePrivateDirectory(folder)
    for (name, content) in [("app.json", data), ("app.json.sig", signature)] {
      let file = folder.appending(path: name)
      try content.write(to: file, options: [.atomic])
      try FileManager.default.setAttributes(
        [.posixPermissions: 0o600], ofItemAtPath: file.path(percentEncoded: false))
    }
  }

  /// The taps of the Homebrew at `prefix`, like "tyldra/tools". The prefix comes from where
  /// keynook is installed, never from a path written into the binary: Homebrew can't bottle a
  /// formula whose binary names its own prefix.
  public static func installedTaps(prefix: URL) -> Set<String> {
    var taps: Set<String> = []
    let files = FileManager.default
    // Apple silicon keeps the taps under the prefix; Intel under <prefix>/Homebrew.
    let roots = [
      prefix.appending(path: "Library/Taps"), prefix.appending(path: "Homebrew/Library/Taps"),
    ].map { $0.path(percentEncoded: false) }
    for root in roots {
      for user in (try? files.contentsOfDirectory(atPath: root)) ?? [] {
        for repository in (try? files.contentsOfDirectory(atPath: root + "/" + user)) ?? []
        where repository.hasPrefix("homebrew-") {
          taps.insert(user + "/" + repository.dropFirst("homebrew-".count))
        }
      }
    }
    return taps
  }

  /// `source.tap` of a Homebrew install receipt.
  public static func tap(inReceipt data: Data) -> String? {
    struct Receipt: Decodable {
      struct Source: Decodable { var tap: String? }
      var source: Source?
    }
    return (try? JSONDecoder().decode(Receipt.self, from: data))?.source?.tap
  }
}

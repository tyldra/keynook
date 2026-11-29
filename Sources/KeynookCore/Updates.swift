public import Foundation

/// A published Keynook release, read from GitHub's releases API.
public struct Release: Sendable, Equatable {
  public let version: String
  public let archive: URL
  public let checksum: URL

  public static let feed = URL(
    string: "https://api.github.com/repos/tyldra/keynook/releases/latest")!

  /// The release in a `releases/latest` response, when it has both of Keynook's assets.
  public static func parse(_ data: Data) -> Release? {
    struct Payload: Decodable {
      struct Asset: Decodable {
        let name: String
        let url: URL
        enum CodingKeys: String, CodingKey {
          case name
          case url = "browser_download_url"
        }
      }
      let tag: String
      let draft: Bool?
      let prerelease: Bool?
      let assets: [Asset]
      enum CodingKeys: String, CodingKey {
        case tag = "tag_name"
        case draft, prerelease, assets
      }
    }
    guard let payload = try? JSONDecoder().decode(Payload.self, from: data),
      payload.draft != true, payload.prerelease != true, payload.tag.hasPrefix("v")
    else { return nil }
    let version = String(payload.tag.dropFirst())
    guard isVersion(version) else { return nil }
    let name = "keynook-\(version)-macos.tar.gz"
    let assets = Dictionary(payload.assets.map { ($0.name, $0.url) }) { first, _ in
      first
    }
    guard let archive = assets[name], let checksum = assets[name + ".sha256"],
      archive.host() == "github.com", checksum.host() == "github.com"
    else { return nil }
    return Release(version: version, archive: archive, checksum: checksum)
  }

  /// MAJOR.MINOR.PATCH, digits only.
  public static func isVersion(_ text: String) -> Bool {
    let parts = text.split(separator: ".", omittingEmptySubsequences: false)
    return parts.count == 3
      && parts.allSatisfy { !$0.isEmpty && $0.allSatisfy(\.isASCII) && $0.allSatisfy(\.isNumber) }
  }

  /// Whether `version` is later than `current`, compared part by part.
  public static func isNewer(_ version: String, than current: String) -> Bool {
    guard isVersion(version), isVersion(current) else { return false }
    let new = version.split(separator: ".").compactMap { Int($0) }
    let old = current.split(separator: ".").compactMap { Int($0) }
    return new.lexicographicallyPrecedes(old) == false && new != old
  }
}

/// How this copy of keynook was installed, which decides how it updates.
public enum Installation: Equatable, Sendable {
  /// By Homebrew: `brew upgrade keynook` updates it.
  case homebrew(brew: String)
  /// By hand: Keynook replaces the file itself.
  case manual(URL)

  /// Reads it from the real path of the running executable: Homebrew keeps formulas in
  /// `<prefix>/Cellar/keynook/<version>/`.
  public static func of(executable: URL) -> Installation {
    let real = executable.resolvingSymlinksInPath()
    let path = real.path(percentEncoded: false)
    if let range = path.range(of: "/Cellar/keynook/") {
      let prefix = String(path[..<range.lowerBound])
      return .homebrew(brew: prefix + "/bin/brew")
    }
    return .manual(real)
  }
}

/// What the update check remembers, in `update.json` next to the registry.
public struct UpdateState: Codable, Sendable, Equatable {
  /// When GitHub last answered.
  public var checked: Date?
  /// The newest version GitHub reported then.
  public var latest: String?
  /// When a person was last told about a new version, so it shows at most once a day.
  public var told: Date?
  /// Install new versions at login, through the login agent. On unless someone turned it off.
  public var automatic: Bool
  /// Whether someone chose `automatic` themselves. Before 0.4.1 the file saved "off" without
  /// anyone choosing it, so a value nobody chose reads as on.
  public var automaticChosen: Bool
  /// When each remote message was last shown, by id.
  public var shown: [String: Date]
  /// The version the full-screen view last offered in its update dialog, so it opens once per
  /// version.
  public var offered: String?

  public init(
    checked: Date? = nil, latest: String? = nil, told: Date? = nil, automatic: Bool = true,
    automaticChosen: Bool = false, shown: [String: Date] = [:], offered: String? = nil
  ) {
    self.offered = offered
    self.checked = checked
    self.latest = latest
    self.told = told
    self.automatic = automatic
    self.automaticChosen = automaticChosen
    self.shown = shown
  }

  public init(from decoder: any Decoder) throws {
    let values = try decoder.container(keyedBy: CodingKeys.self)
    checked = try values.decodeIfPresent(Date.self, forKey: .checked)
    latest = try values.decodeIfPresent(String.self, forKey: .latest)
    told = try values.decodeIfPresent(Date.self, forKey: .told)
    automaticChosen = try values.decodeIfPresent(Bool.self, forKey: .automaticChosen) ?? false
    automatic =
      automaticChosen ? try values.decodeIfPresent(Bool.self, forKey: .automatic) ?? true : true
    shown = try values.decodeIfPresent([String: Date].self, forKey: .shown) ?? [:]
    offered = try values.decodeIfPresent(String.self, forKey: .offered)
  }

  /// The messages due now: a `later` one a day after it was last shown, a `done` one only once.
  public func due(_ items: [RemoteConfig.Item], now: Date) -> [RemoteConfig.Item] {
    items.filter { item in
      guard let last = shown[item.id] else { return true }
      return item.dismissal != .done && now.timeIntervalSince(last) >= 24 * 60 * 60
    }
  }
}

/// Reads and writes `UpdateState`.
public struct UpdateStore: Sendable {
  public let file: URL

  public init(directory: URL) {
    file = directory.appending(path: "update.json")
  }

  /// The saved state; a missing or unreadable file is a fresh state.
  public func load() -> UpdateState {
    let decoder = JSONDecoder()
    decoder.dateDecodingStrategy = .iso8601
    guard let data = try? Data(contentsOf: file),
      let state = try? decoder.decode(UpdateState.self, from: data)
    else { return UpdateState() }
    return state
  }

  public func save(_ state: UpdateState) throws {
    let encoder = JSONEncoder()
    encoder.dateEncodingStrategy = .iso8601
    encoder.outputFormatting = [.prettyPrinted, .sortedKeys]
    do {
      try makePrivateDirectory(file.deletingLastPathComponent())
      try encoder.encode(state).write(to: file, options: [.atomic])
      try FileManager.default.setAttributes(
        [.posixPermissions: 0o600], ofItemAtPath: file.path(percentEncoded: false))
    } catch {
      throw KeynookError("Couldn't save the update settings: \(error.localizedDescription)")
    }
  }
}

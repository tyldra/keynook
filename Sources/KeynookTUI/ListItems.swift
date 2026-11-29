import Foundation
public import KeynookCore

/// The profile on where the screen opened, and the project there, as the header and the detail
/// panel show them. The keynook command works it out; the screen only shows it.
public struct ProfileView: Equatable, Sendable {
  /// Where the profile that's on was chosen.
  public enum Source: Equatable, Sendable {
    /// `keynook profile NAME --here`, for this terminal only.
    case terminal
    /// `keynook profile NAME` in the project's folder.
    case folder
    /// `keynook profile NAME --global`, or Profile everywhere in Settings.
    case everywhere
    /// The project file's first profile, since nothing chose one.
    case fileDefault
  }

  public var profile: Profile?
  public var source: Source?
  /// The project's folder name, when the screen opened inside an allowed project.
  public var project: String?
  /// The profiles the project declares; empty for none, or outside a project.
  public var profiles: [Profile]
  /// The names the project reads and the keys its lines name, for "Used by".
  public var uses: Set<KeyName>

  public init(
    profile: Profile? = nil, source: Source? = nil, project: String? = nil,
    profiles: [Profile] = [], uses: Set<KeyName> = []
  ) {
    self.profile = profile
    self.source = source
    self.project = project
    self.profiles = profiles
    self.uses = uses
  }

  /// The profiles to offer: the project's, or dev and prod.
  var choices: [Profile] { profiles.isEmpty ? [.dev, .prod] : profiles }

  /// Where the profile was chosen, in a few words for the header.
  var sourceWords: String {
    switch source {
    case .terminal: "this terminal"
    case .folder: "this folder"
    case .everywhere: "everywhere"
    case .fileDefault: "the default"
    case nil: ""
    }
  }
}

/// How far a profile switch made in the screen reaches.
public enum ProfileReach: Equatable, Sendable {
  /// Every terminal in the project's folder.
  case folder
  /// Every terminal in any folder, and the apps opened from now on.
  case everywhere
}

/// One line of the key list: a key, a name whose profile keys sit under it, or one of those.
enum ListItem: Equatable {
  /// A key of its own; `profiles` says whether profile keys sit under it.
  case key(KeyRow, hasProfiles: Bool)
  /// A name with profile keys but no key of its own, like DATABASE_URL over DATABASE_URL_DEV.
  case group(KeyName)
  /// NAME_DEV under NAME; `last` draws the tree's corner.
  case variant(KeyRow, Profile, last: Bool)

  /// The key this line stands for, if any; a group has none.
  var row: KeyRow? {
    switch self {
    case .key(let row, _), .variant(let row, _, _): row
    case .group: nil
    }
  }

  /// The name the line shows first: the key's, or the group's.
  var name: KeyName {
    switch self {
    case .key(let row, _), .variant(let row, _, _): row.name
    case .group(let name): name
    }
  }

  /// The name whose profile keys this line belongs to: itself for a key or a group.
  var base: KeyName? {
    switch self {
    case .key(let row, let hasProfiles): hasProfiles ? row.name : nil
    case .group(let name): name
    case .variant(let row, let profile, _): profile.base(of: row.name)
    }
  }
}

/// Puts each NAME_PROFILE key under NAME, in the order the first of them appears. `profiles`
/// are the suffixes that count; `folded` names show without their profile keys; `matching`
/// keeps names that contain it, with every key of a group that has one.
func listItems(
  _ rows: [KeyRow], profiles: [Profile], folded: Set<KeyName>, matching text: String
) -> [ListItem] {
  var variants: [KeyName: [(KeyRow, Profile)]] = [:]
  var baseOf: [KeyName: KeyName] = [:]
  for row in rows {
    for profile in profiles {
      if let base = profile.base(of: row.name) {
        variants[base, default: []].append((row, profile))
        baseOf[row.name] = base
        break
      }
    }
  }
  let byName = Dictionary(rows.map { ($0.name, $0) }, uniquingKeysWith: { first, _ in first })
  let order = profiles.map(\.name)
  func matches(_ name: KeyName) -> Bool {
    text.isEmpty || name.rawValue.localizedCaseInsensitiveContains(text)
  }
  var items: [ListItem] = []
  var placed: Set<KeyName> = []
  for row in rows {
    let base = baseOf[row.name] ?? row.name
    guard !placed.contains(base) else { continue }
    placed.insert(base)
    let members = (variants[base] ?? []).sorted {
      (order.firstIndex(of: $0.1.name) ?? 0) < (order.firstIndex(of: $1.1.name) ?? 0)
    }
    let own = byName[base]
    let names = [base] + members.map(\.0.name)
    guard names.contains(where: matches) else { continue }
    if let own {
      items.append(.key(own, hasProfiles: !members.isEmpty))
    } else {
      items.append(.group(base))
    }
    guard !folded.contains(base) else { continue }
    for (index, member) in members.enumerated() {
      items.append(.variant(member.0, member.1, last: index == members.count - 1))
    }
  }
  return items
}

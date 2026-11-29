public import KeynookCore

/// One key as the screen shows it. It holds what a person may see of the value, never the value.
public struct KeyRow: Equatable, Sendable {
  /// Where the key is now, compared with where its scope says it goes.
  public enum Place: Equatable, Sendable {
    case shellsAndApps
    case appsOutOfDate
    case notInAppsYet
    case shellsOnly
    case onDemand
    case stillInApps
    case noValue
    case unreadable
    case appsUnknown
  }

  public let name: KeyName
  public let scope: KeyScope
  /// The last four characters, for values long enough that they give little away.
  public let ending: String?
  public let length: Int?
  public let place: Place

  public init(_ status: KeyStatus) {
    name = status.name
    scope = status.scope
    switch status.stored {
    case .found(let hint):
      length = hint.length
      ending = hint.ending.map { "…" + $0 }
    case .missing, .failed:
      length = nil
      ending = nil
    }
    place =
      switch (status.stored, status.session, status.scope) {
      case (.missing, _, _): .noValue
      case (.failed, _, _): .unreadable
      case (_, .unknown, _): .appsUnknown
      case (_, .current, .everywhere): .shellsAndApps
      case (_, .stale, .everywhere): .appsOutOfDate
      case (_, .absent, .everywhere): .notInAppsYet
      case (_, _, _) where status.needsPublish: .stillInApps
      case (_, _, .shells): .shellsOnly
      case (_, _, .onDemand): .onDemand
      default: .appsUnknown
      }
  }

  /// The symbol, words and styles for the "goes to" column: where the key goes, or what's
  /// wrong, always in words beside the symbol.
  var status: (symbol: String, text: String, style: Style, symbolStyle: Style) {
    switch place {
    case .shellsAndApps: ("●", "everywhere", [], .accent)
    case .appsOutOfDate: ("●", "old in apps", .warn, .warn)
    case .notInAppsYet: ("●", "not in apps yet", .warn, .warn)
    case .shellsOnly: ("◐", "shells", .quiet, .quiet)
    case .onDemand: ("○", "on demand", .quiet, .quiet)
    case .stillInApps: ("●", "still in apps", .warn, .warn)
    case .noValue: ("×", "no value", .bad, .bad)
    case .unreadable: ("×", "unreadable", .bad, .bad)
    case .appsUnknown: ("○", "apps unknown", .warn, .warn)
    }
  }

  /// Whether the key needs something done: a value, a publish or a check.
  var isProblem: Bool {
    switch place {
    case .shellsAndApps, .shellsOnly, .onDemand: false
    default: true
    }
  }

  /// One sentence about the selected key: what it reaches, and the key that fixes a problem.
  var explanation: String {
    switch place {
    case .shellsAndApps: "Every new terminal, and every app you open from now on, gets it."
    case .appsOutOfDate: "Apps have an older value. Press p to publish the current one."
    case .notInAppsYet: "Apps don't have it yet. Press p to publish."
    case .shellsOnly: "New terminals get it. Apps never do."
    case .onDemand: "Only a command that names it gets it: keynook run --only \(name) -- …"
    case .stillInApps: "Its scope keeps it out of apps, but the session still has it. Press p."
    case .noValue: "The Keychain has no value for it. Press e to set one."
    case .unreadable: "The Keychain wouldn't return its value. Press c to run the checks."
    case .appsUnknown: "Couldn't read the login session. Press c to run the checks."
    }
  }
}

extension KeyScope {
  /// ● everywhere, ◐ shells, ○ on demand: the shape says how far the key reaches.
  var symbol: String {
    switch self {
    case .everywhere: "●"
    case .shells: "◐"
    case .onDemand: "○"
    }
  }

  var label: String {
    switch self {
    case .everywhere: "everywhere"
    case .shells: "shells"
    case .onDemand: "on demand"
    }
  }

  /// Where the scope sends a key, as words that follow "goes to": "every new terminal, …".
  /// `name` fills in the command for an on-demand key.
  func meaning(for name: String = "NAME") -> String {
    switch self {
    case .everywhere: "every new terminal, and every app you open from now on, like your editor"
    case .shells: "new terminals only; apps like your editor never get it"
    case .onDemand: "only a command you start with keynook run --only \(name)"
    }
  }
}

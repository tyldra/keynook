public import KeynookCore

/// What the settings dialog shows, read fresh each time it opens or changes.
public struct SettingsState: Equatable, Sendable {
  /// The shell's startup file loads Keynook, so new terminals get the keys.
  public var terminals: Bool
  /// That startup file, as shown to people, like ~/.zshrc.
  public var shellFile: String
  /// The login agent is installed: apps opened after login get the keys.
  public var openAtLogin: Bool
  /// The login agent installs new versions at each login.
  public var automaticUpdates: Bool
  public var clipboardSeconds: Int
  /// The shell running keynook loads the shell integration.
  public var shellReady: Bool
  public var version: String
  /// A newer version known from the last update check.
  public var newerVersion: String?
  public var keyCount: Int
  public var accent: Accent
  /// The profile on everywhere; nil for none.
  public var profile: String?

  public init(
    terminals: Bool, shellFile: String = "~/.zshrc", openAtLogin: Bool, automaticUpdates: Bool,
    clipboardSeconds: Int, shellReady: Bool, version: String, newerVersion: String? = nil,
    keyCount: Int = 0, accent: Accent = .terminal, profile: String? = nil
  ) {
    self.accent = accent
    self.profile = profile
    self.terminals = terminals
    self.shellFile = shellFile
    self.openAtLogin = openAtLogin
    self.automaticUpdates = automaticUpdates
    self.clipboardSeconds = clipboardSeconds
    self.shellReady = shellReady
    self.version = version
    self.newerVersion = newerVersion
    self.keyCount = keyCount
  }
}

/// One change made in settings or the setup dialog.
public enum SettingsChange: Equatable, Sendable {
  case terminals(Bool)
  case openAtLogin(Bool)
  case automaticUpdates(Bool)
  case clipboardSeconds(Int)
  case accent(Accent)
  /// The profile on everywhere, or nil for none.
  case profile(String?)
  /// The setup dialog was answered, either way; it doesn't open by itself again.
  case setupOffered
  /// The update dialog opened by itself for this version; it doesn't again for the same one.
  case updateOffered(String)
}

/// How the screen reads and changes settings; the keynook command supplies the real ones.
public struct SettingsAccess {
  public let load: () -> SettingsState
  public let apply: (SettingsChange) throws -> Void
  /// Asks for the newest release now; returns its version when it's newer than this one.
  public let checkForUpdate: (() throws -> String?)?

  public init(
    load: @escaping () -> SettingsState, apply: @escaping (SettingsChange) throws -> Void,
    checkForUpdate: (() throws -> String?)? = nil
  ) {
    self.load = load
    self.apply = apply
    self.checkForUpdate = checkForUpdate
  }
}

/// Why the full-screen view closed.
public enum UIExit: Equatable, Sendable {
  case quit
  /// Uninstall was confirmed; it runs once the terminal is back to normal.
  case uninstall
  /// Update now was pressed for this version; it installs once the terminal is back to normal.
  case update(String)
}

/// A row of the settings dialog: a choice, or one of the two buttons at the end.
enum SettingsRow: Int, CaseIterable {
  case terminals, openAtLogin, automaticUpdates, clipboard, profile, accent, checkUpdates,
    uninstall

  /// The profiles Settings offers for everywhere; any other name is set with the command.
  static let profileChoices = ["off", "dev", "prod"]

  /// The rows drawn as buttons below the choices.
  var isButton: Bool { self == .checkUpdates || self == .uninstall }

  var title: String {
    switch self {
    case .terminals: "Terminals"
    case .openAtLogin: "Open at login"
    case .automaticUpdates: "Automatic updates"
    case .clipboard: "Clear clipboard after"
    case .profile: "Profile everywhere"
    case .accent: "Accent colour"
    case .checkUpdates: "Check for updates"
    case .uninstall: "Uninstall Keynook…"
    }
  }

  var choices: [String] {
    switch self {
    case .terminals, .openAtLogin, .automaticUpdates: ["on", "off"]
    case .clipboard: Preferences.clipboardChoices.map { "\($0) s" }
    case .profile: Self.profileChoices
    case .accent: Accent.allCases.map(\.rawValue)
    case .checkUpdates, .uninstall: []
    }
  }

  func choice(in state: SettingsState) -> Int {
    switch self {
    case .terminals: state.terminals ? 0 : 1
    case .openAtLogin: state.openAtLogin ? 0 : 1
    case .automaticUpdates: state.automaticUpdates ? 0 : 1
    case .clipboard: Preferences.clipboardChoices.firstIndex(of: state.clipboardSeconds) ?? 2
    case .profile: Self.profileChoices.firstIndex(of: state.profile ?? "off") ?? 0
    case .accent: Accent.allCases.firstIndex(of: state.accent) ?? 0
    case .checkUpdates, .uninstall: 0
    }
  }

  func change(to choice: Int) -> SettingsChange? {
    switch self {
    case .terminals: .terminals(choice == 0)
    case .openAtLogin: .openAtLogin(choice == 0)
    case .automaticUpdates: .automaticUpdates(choice == 0)
    case .clipboard: .clipboardSeconds(Preferences.clipboardChoices[choice])
    case .profile: .profile(choice == 0 ? nil : Self.profileChoices[choice])
    case .accent: .accent(Accent.allCases[choice])
    case .checkUpdates, .uninstall: nil
    }
  }

  func meaning(in state: SettingsState) -> String {
    switch self {
    case .terminals:
      switch (state.terminals, state.openAtLogin) {
      case (true, _):
        "New terminals get your keys, from a marked line Keynook keeps in \(state.shellFile)."
      case (false, true):
        "\(state.shellFile) is untouched. Terminal apps you open after login still get keys that go everywhere, through Open at login; reopen one after a change. Keys for shells only need this on."
      case (false, false):
        "Terminals don't get your keys. On adds one marked line to \(state.shellFile)."
      }
    case .openAtLogin:
      state.openAtLogin
        ? "At each login, Keynook gives your keys to the apps you open. It runs once and exits."
        : "Apps get your keys only after you press p or run keynook publish."
    case .automaticUpdates:
      switch (state.automaticUpdates, state.openAtLogin) {
      case (true, true): "New versions install at each login."
      case (true, false): "New versions install at login once Open at login is on."
      case (false, _): "Keynook tells you when a new version is out."
      }
    case .clipboard:
      "A copied value leaves the clipboard after \(state.clipboardSeconds) seconds."
    case .profile:
      state.profile.map {
        "Every terminal, and the apps you open, get NAME from NAME_\($0.uppercased()) when you have one. Reopen apps that are open. A project or terminal that chose its own profile keeps it."
      } ?? "Every key goes by its own name. A project or a terminal can still choose a profile."
    case .accent:
      state.accent == .terminal
        ? "The selection, focus and highlights use your terminal's own cyan."
        : "The selection, focus and highlights use \(state.accent.rawValue), made readable on your terminal's background."
    case .checkUpdates:
      state.newerVersion.map { "Keynook \($0) is out. Press enter to install it." }
        ?? "Asks GitHub whether a version newer than \(state.version) is out."
    case .uninstall:
      "Removes everything Keynook added or changed, your keys included, and the program itself."
    }
  }

  /// What the notice says after the change.
  func done(in state: SettingsState) -> String {
    switch self {
    case .terminals:
      state.terminals
        ? "Terminals on. New terminals get your keys."
        : "Terminals off: \(state.shellFile) is back."
    case .openAtLogin: "Open at login \(state.openAtLogin ? "on" : "off")."
    case .automaticUpdates: "Automatic updates \(state.automaticUpdates ? "on" : "off")."
    case .clipboard: "The clipboard clears after \(state.clipboardSeconds) seconds."
    case .profile:
      state.profile.map { "Profile \($0) on everywhere. Reopen apps to give them its values." }
        ?? "No profile everywhere. Reopen apps to give them the plain keys."
    case .accent: "Accent colour: \(state.accent.rawValue)."
    case .checkUpdates, .uninstall: ""
    }
  }
}

/// The parts of the setup dialog, in focus order.
enum SetupPart: Int, CaseIterable { case terminals, apps, notNow, setUp }

/// Keys written in plain text in a shell startup file, which the starter offers to import.
public struct FoundKeys: Equatable, Sendable {
  /// As shown, like ~/.zshrc.
  public let file: String
  /// The path import reads.
  public let path: String
  public let count: Int

  public init(file: String, path: String, count: Int) {
    self.file = file
    self.path = path
    self.count = count
  }
}

/// The choices of the starter's second step, bringing keys in, in focus order.
enum StarterPart: Equatable {
  case importFound(FoundKeys)
  case importFile, addKey, later

  var title: String {
    switch self {
    case .importFound(let found):
      "Import \(found.count == 1 ? "the key" : "the \(found.count) keys") in \(found.file)"
    case .importFile: "Import a .env, .json or .csv file"
    case .addKey: "Add a key"
    case .later: "Later"
    }
  }

  var meaning: String {
    switch self {
    case .importFound(let found):
      "\(found.file) sets \(found.count == 1 ? "a key" : "keys") in plain text. Importing copies them into the Keychain; then delete those lines."
    case .importFile: "From a project, a password manager export or a backup."
    case .addKey: "Type or paste a name and a value."
    case .later: "Press a to add or i to import whenever you like."
    }
  }
}

/// The parts of the uninstall dialog, in focus order.
enum UninstallPart: Int, CaseIterable { case keep, export, uninstall }

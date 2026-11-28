import KeynookCore

/// What the settings dialog shows, read fresh each time it opens or changes.
public struct SettingsState: Equatable, Sendable {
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

  public init(
    openAtLogin: Bool, automaticUpdates: Bool, clipboardSeconds: Int, shellReady: Bool,
    version: String, newerVersion: String? = nil
  ) {
    self.openAtLogin = openAtLogin
    self.automaticUpdates = automaticUpdates
    self.clipboardSeconds = clipboardSeconds
    self.shellReady = shellReady
    self.version = version
    self.newerVersion = newerVersion
  }
}

/// One change made in the settings dialog.
public enum SettingsChange: Equatable, Sendable {
  case openAtLogin(Bool)
  case automaticUpdates(Bool)
  case clipboardSeconds(Int)
}

/// How the screen reads and changes settings; the keynook command supplies the real ones.
public struct SettingsAccess {
  public let load: () -> SettingsState
  public let apply: (SettingsChange) throws -> Void

  public init(
    load: @escaping () -> SettingsState, apply: @escaping (SettingsChange) throws -> Void
  ) {
    self.load = load
    self.apply = apply
  }
}

/// A row of the settings dialog with choices; the rows below them only inform.
enum SettingsRow: Int, CaseIterable {
  case openAtLogin, automaticUpdates, clipboard

  var title: String {
    switch self {
    case .openAtLogin: "Open at login"
    case .automaticUpdates: "Automatic updates"
    case .clipboard: "Clear clipboard after"
    }
  }

  var choices: [String] {
    switch self {
    case .openAtLogin, .automaticUpdates: ["on", "off"]
    case .clipboard: Preferences.clipboardChoices.map { "\($0) s" }
    }
  }

  func choice(in state: SettingsState) -> Int {
    switch self {
    case .openAtLogin: state.openAtLogin ? 0 : 1
    case .automaticUpdates: state.automaticUpdates ? 0 : 1
    case .clipboard: Preferences.clipboardChoices.firstIndex(of: state.clipboardSeconds) ?? 2
    }
  }

  func change(to choice: Int) -> SettingsChange {
    switch self {
    case .openAtLogin: .openAtLogin(choice == 0)
    case .automaticUpdates: .automaticUpdates(choice == 0)
    case .clipboard: .clipboardSeconds(Preferences.clipboardChoices[choice])
    }
  }

  func meaning(in state: SettingsState) -> String {
    switch self {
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
    }
  }

  /// What the notice says after the change.
  func done(in state: SettingsState) -> String {
    switch self {
    case .openAtLogin: "Open at login \(state.openAtLogin ? "on" : "off")."
    case .automaticUpdates: "Automatic updates \(state.automaticUpdates ? "on" : "off")."
    case .clipboard: "The clipboard clears after \(state.clipboardSeconds) seconds."
    }
  }
}

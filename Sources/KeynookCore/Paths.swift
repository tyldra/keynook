import Foundation

/// Where Keynook keeps its files, and the settings tests and other setups can override.
public struct KeynookEnvironment: Sendable {
  public let home: URL
  /// The folder for the registry: `KEYNOOK_CONFIG_DIR`, else
  /// `$XDG_CONFIG_HOME/keynook`, else `~/.config/keynook`.
  public let configDirectory: URL
  /// The first part of each Keychain item's service name: `KEYNOOK_SERVICE_PREFIX`, else
  /// `keynook`.
  public let servicePrefix: String

  public init(variables: [String: String], home: URL) {
    self.home = home
    if let directory = variables["KEYNOOK_CONFIG_DIR"], !directory.isEmpty {
      configDirectory = URL(filePath: directory, directoryHint: .isDirectory)
    } else if let xdg = variables["XDG_CONFIG_HOME"], xdg.hasPrefix("/") {
      configDirectory = URL(filePath: xdg, directoryHint: .isDirectory).appending(path: "keynook")
    } else {
      configDirectory = home.appending(path: ".config/keynook", directoryHint: .isDirectory)
    }
    let prefix = variables["KEYNOOK_SERVICE_PREFIX"] ?? ""
    servicePrefix = prefix.isEmpty ? KeychainStore.defaultServicePrefix : prefix
  }

  public var registryFile: URL { configDirectory.appending(path: "keys") }

  /// Shortens a path under the home folder to `~/...` for display.
  public func display(_ url: URL) -> String {
    let path = url.path
    let homePath = home.path
    guard path.hasPrefix(homePath + "/") else { return path }
    return "~" + path.dropFirst(homePath.count)
  }
}

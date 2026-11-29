import ArgumentParser
import Foundation
import KeynookCore

/// The objects every command works with, built from this process's environment.
struct Context {
  let environment: KeynookEnvironment
  let vault: Vault
  let agent: LoginAgent
  /// The path this keynook runs from, for the login agent and shell integration to call back.
  let executable: String

  /// The project files the person allowed.
  var trust: ProjectTrust { ProjectTrust(directory: environment.configDirectory) }

  /// The profile on everywhere, from `keynook profile NAME --global` or Settings.
  var globalProfile: Profile? {
    PreferenceStore(directory: environment.configDirectory).load().globalProfile
  }

  /// Tells every open terminal to load its keys again at its next command.
  func keysChanged() { ChangeStamp(directory: environment.configDirectory).bump() }

  /// Deletes the access log versions up to 0.3.4 kept, so nothing of it stays behind.
  func removeOldAccessLog() {
    for name in ["access.log", "access.log.1"] {
      try? FileManager.default.removeItem(at: environment.configDirectory.appending(path: name))
    }
  }

  static func current() -> Context {
    let variables = ProcessInfo.processInfo.environment
    let home = FileManager.default.homeDirectoryForCurrentUser
    let environment = KeynookEnvironment(variables: variables, home: home)
    let preferences = PreferenceStore(directory: environment.configDirectory)
    let vault = Vault(
      registry: Registry(file: environment.registryFile),
      store: KeychainStore(servicePrefix: environment.servicePrefix),
      session: LaunchdSession(), profile: { preferences.load().globalProfile },
      overrideLog: OverrideLog(directory: environment.configDirectory))
    return Context(
      environment: environment, vault: vault, agent: LoginAgent(home: home),
      executable: executablePath(variables: variables))
  }

  /// The path as it was called, without resolving symlinks, so a link that a package manager
  /// keeps up to date stays the path the agent runs.
  private static func executablePath(variables: [String: String]) -> String {
    let fileManager = FileManager.default
    let invoked = CommandLine.arguments.first ?? "keynook"
    if invoked.contains("/") {
      let base = URL(filePath: fileManager.currentDirectoryPath, directoryHint: .isDirectory)
      return URL(filePath: invoked, relativeTo: base).standardizedFileURL.path(
        percentEncoded: false)
    }
    // Only absolute folders: a relative entry such as "." would make shells and the login
    // agent run whatever keynook is in the folder they happen to be in.
    for directory in (variables["PATH"] ?? "").split(separator: ":") where directory.hasPrefix("/")
    {
      let candidate = "\(directory)/\(invoked)"
      if fileManager.isExecutableFile(atPath: candidate) { return candidate }
    }
    return Bundle.main.executablePath ?? invoked
  }
}

/// Converts a command-line name into a `KeyName`, reporting a bad one as a usage error.
func keyName(_ raw: String) throws -> KeyName {
  do {
    return try KeyName(raw)
  } catch {
    throw ValidationError(error.description)
  }
}

/// NAME, or NAME_PROFILE with a profile: the key that holds that profile's value.
func profiledName(_ raw: String, _ profile: String?) throws -> KeyName {
  let name = try keyName(raw)
  guard let profile else { return name }
  let chosen = try Profile(profile)
  guard let variant = chosen.variant(of: name) else {
    throw ValidationError("\(name)\(chosen.suffix) isn't a name Keynook can store.")
  }
  return variant
}

/// Names for shell completion, read from the registry.
@Sendable func completeKeyNames(_ arguments: [String], _ index: Int, _ prefix: String) -> [String] {
  let names = (try? Context.current().vault.names()) ?? []
  return names.map(\.rawValue).filter { $0.hasPrefix(prefix) }
}

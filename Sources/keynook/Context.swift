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

  var accessLog: AccessLog { AccessLog(directory: environment.configDirectory) }

  /// Notes that values of `keys` left Keynook, and which programs asked for them. A log that
  /// can't be written is a warning, not a failure: the keys still go where they were asked for.
  func recordAccess(_ action: AccessRecord.Action, keys: [KeyName], command: String? = nil) {
    guard !keys.isEmpty else { return }
    let record = AccessRecord(
      time: Date(), action: action, keys: keys, command: command,
      askedBy: ProcessAncestry.callers())
    do {
      try accessLog.record(record)
    } catch {
      Terminal.warn(KeynookError.wrapping(error).message)
    }
  }

  static func current() -> Context {
    let variables = ProcessInfo.processInfo.environment
    let home = FileManager.default.homeDirectoryForCurrentUser
    let environment = KeynookEnvironment(variables: variables, home: home)
    let vault = Vault(
      registry: Registry(file: environment.registryFile),
      store: KeychainStore(servicePrefix: environment.servicePrefix),
      session: LaunchdSession())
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

/// Names for shell completion, read from the registry.
@Sendable func completeKeyNames(_ arguments: [String], _ index: Int, _ prefix: String) -> [String] {
  let names = (try? Context.current().vault.names()) ?? []
  return names.map(\.rawValue).filter { $0.hasPrefix(prefix) }
}

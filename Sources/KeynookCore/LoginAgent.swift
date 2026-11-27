import Foundation

/// A launchd agent that runs `keynook publish` at each login, so apps opened afterwards
/// get every key in their environment.
public struct LoginAgent: Sendable {
  public static let label = "keynook.publish"
  static let tool = "/bin/launchctl"

  public let plistFile: URL
  public let logFile: URL
  private let runner: any CommandRunner

  public init(home: URL, runner: any CommandRunner = SystemCommandRunner()) {
    plistFile = home.appending(path: "Library/LaunchAgents/\(Self.label).plist")
    logFile = home.appending(path: "Library/Logs/keynook.log")
    self.runner = runner
  }

  private var domain: String { "gui/\(getuid())" }

  public func propertyList(executable: String) throws -> Data {
    let plist: [String: Any] = [
      "Label": Self.label,
      "ProgramArguments": [executable, "publish", "--quiet"],
      "RunAtLoad": true,
      "ProcessType": "Background",
      "StandardErrorPath": logFile.path,
    ]
    return try PropertyListSerialization.data(fromPropertyList: plist, format: .xml, options: 0)
  }

  /// Writes the agent and loads it, which also runs it once now.
  public func install(executable: String) throws {
    let fileManager = FileManager.default
    do {
      try fileManager.createDirectory(
        at: plistFile.deletingLastPathComponent(), withIntermediateDirectories: true)
      try fileManager.createDirectory(
        at: logFile.deletingLastPathComponent(), withIntermediateDirectories: true)
      try propertyList(executable: executable).write(to: plistFile, options: .atomic)
    } catch {
      throw KeynookError("Couldn't write \(plistFile.path): \(error.localizedDescription)")
    }
    // Unload an earlier copy first; it fails harmlessly when none is loaded.
    _ = try runner.run(Self.tool, ["bootout", "\(domain)/\(Self.label)"], input: nil)
    var result = ProcessResult(status: 0)
    // launchd can take a moment to finish unloading, and refuses to load the same label until
    // it has, so try a few times.
    for attempt in 1...5 {
      result = try runner.run(Self.tool, ["bootstrap", domain, plistFile.path], input: nil)
      if result.status == 0 { return }
      if attempt < 5 { usleep(200_000) }
    }
    throw KeynookError("launchctl couldn't load the login agent: \(result.stderrText)")
  }

  /// Unloads and deletes the agent. Returns false when it wasn't installed.
  public func uninstall() throws -> Bool {
    _ = try runner.run(Self.tool, ["bootout", "\(domain)/\(Self.label)"], input: nil)
    guard FileManager.default.fileExists(atPath: plistFile.path) else { return false }
    do {
      try FileManager.default.removeItem(at: plistFile)
    } catch {
      throw KeynookError("Couldn't delete \(plistFile.path): \(error.localizedDescription)")
    }
    return true
  }

  public func status() -> AgentStatus {
    guard let data = try? Data(contentsOf: plistFile) else { return .notInstalled }
    let plist = try? PropertyListSerialization.propertyList(from: data, format: nil)
    let program = ((plist as? [String: Any])?["ProgramArguments"] as? [String])?.first
    // Only the exit status is used: launchctl's output for a service can include the
    // environment it runs with, which holds every published key.
    let listed = try? runner.run(Self.tool, ["list", Self.label], input: nil)
    return .installed(program: program, loaded: listed?.status == 0)
  }
}

public enum AgentStatus: Sendable, Equatable {
  case notInstalled
  case installed(program: String?, loaded: Bool)
}

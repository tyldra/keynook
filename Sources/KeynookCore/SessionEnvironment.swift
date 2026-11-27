/// The environment that programs started from now on inherit.
public protocol SessionEnvironment: Sendable {
  func value(of name: KeyName) throws -> String?
  func set(_ value: SecretValue, for name: KeyName) throws
  func unset(_ name: KeyName) throws
}

/// The launchd environment of the login session. Apps opened after a change inherit it; apps
/// that are already running keep the environment they started with.
///
/// `launchctl setenv` takes the value as an argument, so it is visible to `ps` for the
/// moment `launchctl` runs. launchd offers no other way to set a session variable.
public struct LaunchdSession: SessionEnvironment {
  static let tool = "/bin/launchctl"
  private let runner: any CommandRunner

  public init(runner: any CommandRunner = SystemCommandRunner()) {
    self.runner = runner
  }

  public func value(of name: KeyName) throws -> String? {
    let result = try runner.run(Self.tool, ["getenv", name.rawValue], input: nil)
    guard result.status == 0 else {
      throw KeynookError("launchctl couldn't read \(name): \(result.stderrText)")
    }
    var text = result.stdoutText
    if text.hasSuffix("\n") { text.removeLast() }
    return text.isEmpty ? nil : text
  }

  public func set(_ value: SecretValue, for name: KeyName) throws {
    let result = try runner.run(Self.tool, ["setenv", name.rawValue, value.exposed], input: nil)
    guard result.status == 0 else {
      throw KeynookError("launchctl couldn't publish \(name): \(result.stderrText)")
    }
  }

  public func unset(_ name: KeyName) throws {
    let result = try runner.run(Self.tool, ["unsetenv", name.rawValue], input: nil)
    guard result.status == 0 else {
      throw KeynookError("launchctl couldn't remove \(name): \(result.stderrText)")
    }
  }
}

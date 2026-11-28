public import Foundation

/// Connects a shell to Keynook. Keynook's shell code lives in its own file in the config folder
/// (`shell.zsh` or `shell.bash`), which Keynook rewrites when it changes; the shell's startup
/// file only gets a marked line that sources it, and only while that file exists. Uninstalling
/// removes the line and the file.
public struct ShellSetup: Sendable {
  public static let begin = "# >>> keynook >>>"
  public static let end = "# <<< keynook <<<"

  public let shell: Shell
  /// The startup file: ~/.zshrc (under ZDOTDIR when set), or ~/.bash_profile, which the
  /// terminal apps on macOS run for each new window.
  public let file: URL
  /// Keynook's own shell code.
  public let script: URL
  /// The home folder, to show and write paths as ~/….
  public let home: URL

  public init(shell: Shell, file: URL, script: URL, home: URL) {
    self.shell = shell
    self.file = file
    self.script = script
    self.home = home
  }

  /// Both shells Keynook supports, for this user.
  public static func all(home: URL, configDirectory: URL, variables: [String: String])
    -> [ShellSetup]
  {
    let zsh = variables["ZDOTDIR"].map { URL(filePath: $0, directoryHint: .isDirectory) } ?? home
    return [
      ShellSetup(
        shell: .zsh, file: zsh.appending(path: ".zshrc"),
        script: configDirectory.appending(path: "shell.zsh"), home: home),
      ShellSetup(
        shell: .bash, file: home.appending(path: ".bash_profile"),
        script: configDirectory.appending(path: "shell.bash"), home: home),
    ]
  }

  /// The one for the user's login shell, from SHELL; zsh, the macOS default, otherwise.
  public static func preferred(home: URL, configDirectory: URL, variables: [String: String])
    -> ShellSetup
  {
    let all = all(home: home, configDirectory: configDirectory, variables: variables)
    return (variables["SHELL"] ?? "").hasSuffix("/bash") ? all[1] : all[0]
  }

  /// A path under the home folder as ~/…, which shells expand; any other path as it is.
  public func display(_ url: URL) -> String {
    let path = url.path(percentEncoded: false)
    let homePath = home.path(percentEncoded: false)
    let prefix = homePath.hasSuffix("/") ? homePath : homePath + "/"
    return path.hasPrefix(prefix) ? "~/" + path.dropFirst(prefix.count) : path
  }

  /// The marked lines for the startup file.
  public var block: String {
    let path = display(script)
    // Plain paths stay readable in someone's startup file; anything else is quoted.
    let safe = path.allSatisfy {
      $0.isASCII && ($0.isLetter || $0.isNumber || "_-./~".contains($0))
    }
    let quoted =
      safe
      ? path
      : path.hasPrefix("~/") ? "~/" + shellQuoted(String(path.dropFirst(2))) : shellQuoted(path)
    return """
      \(Self.begin)
      [ -r \(quoted) ] && source \(quoted)
      \(Self.end)

      """
  }

  /// The first line of Keynook's shell file, naming the version that wrote it.
  static func header(version: String, shell: Shell) -> String {
    "# Keynook \(version) for \(shell.rawValue). Keynook rewrites this file; edits here are lost."
  }

  private var text: String {
    (try? String(contentsOf: file.resolvingSymlinksInPath(), encoding: .utf8)) ?? ""
  }

  /// Whether the startup file loads Keynook: Keynook's line, or one someone wrote by hand.
  public var isInstalled: Bool {
    let text = text
    return text.contains(Self.begin) || !Self.handWrittenLines(in: text).isEmpty
  }

  /// Writes Keynook's shell file and adds the marked line at the end of the startup file,
  /// unless it loads Keynook already.
  public func install(executable: String, version: String) throws {
    try writeScript(executable: executable, version: version)
    guard !isInstalled else { return }
    var text = text
    if !text.isEmpty && !text.hasSuffix("\n") { text += "\n" }
    if !text.isEmpty { text += "\n" }
    try write(text + block, to: file, keepingPermissions: true)
  }

  /// Rewrites Keynook's shell file when another version wrote it, so an upgrade reaches new
  /// terminals without touching the startup file. Does nothing when the file isn't there.
  public func refresh(executable: String, version: String) {
    guard
      let first = try? String(contentsOf: script, encoding: .utf8).prefix(while: { $0 != "\n" }),
      String(first) != Self.header(version: version, shell: shell)
    else { return }
    try? writeScript(executable: executable, version: version)
  }

  /// Removes Keynook's line, the line Keynook's docs once asked people to add, and Keynook's
  /// shell file. Returns whether the startup file changed; a hand-written line of another
  /// shape stays, and `handWrittenLines` finds it.
  @discardableResult
  public func uninstall() throws -> Bool {
    try? FileManager.default.removeItem(at: script)
    var lines = text.components(separatedBy: "\n")
    var removed = false
    if let start = lines.firstIndex(of: Self.begin),
      let end = lines[start...].firstIndex(of: Self.end)
    {
      lines.removeSubrange(start...end)
      // The blank line install put before the block.
      if start > 0, lines[start - 1].isEmpty, start == lines.count || lines[start].isEmpty {
        lines.remove(at: start - 1)
      }
      removed = true
    }
    let documented = "eval \"$(keynook init \(shell.rawValue))\""
    let before = lines.count
    lines.removeAll { $0.trimmingCharacters(in: .whitespaces) == documented }
    removed = removed || lines.count != before
    guard removed else { return false }
    try write(lines.joined(separator: "\n"), to: file, keepingPermissions: true)
    return true
  }

  /// Lines outside Keynook's block that load keynook's shell code.
  public static func handWrittenLines(in text: String) -> [String] {
    var inside = false
    return text.components(separatedBy: "\n").filter { line in
      if line == begin { inside = true }
      defer { if line == end { inside = false } }
      let trimmed = line.trimmingCharacters(in: .whitespaces)
      return !inside && !trimmed.hasPrefix("#") && trimmed.contains("keynook")
        && trimmed.contains(" init ")
    }
  }

  private func writeScript(executable: String, version: String) throws {
    try makePrivateDirectory(script.deletingLastPathComponent())
    let text =
      Self.header(version: version, shell: shell) + "\n"
      + shell.integration(executable: executable)
    try write(text, to: script, keepingPermissions: false)
  }

  /// Writes through a symlink (dotfiles managers keep startup files elsewhere), keeping the
  /// startup file's permissions.
  private func write(_ text: String, to url: URL, keepingPermissions: Bool) throws {
    let target = url.resolvingSymlinksInPath()
    let path = target.path(percentEncoded: false)
    let permissions =
      keepingPermissions
      ? (try? FileManager.default.attributesOfItem(atPath: path))?[.posixPermissions] : nil
    do {
      try Data(text.utf8).write(to: target, options: [.atomic])
      if let permissions {
        try FileManager.default.setAttributes([.posixPermissions: permissions], ofItemAtPath: path)
      }
    } catch {
      throw KeynookError("Couldn't change \(display(url)): \(error.localizedDescription)")
    }
  }
}

import ArgumentParser
import Darwin
import Foundation
import KeynookCore

/// Setting Keynook up, writing keys out, and taking it all away again, shared by the commands
/// and the full-screen view.
enum Lifecycle {
  static func shells(_ context: Context) -> [ShellSetup] {
    ShellSetup.all(
      home: context.environment.home, configDirectory: context.environment.configDirectory,
      variables: ProcessInfo.processInfo.environment)
  }

  /// The shell this person uses, whose startup file Keynook connects.
  static func shell(_ context: Context) -> ShellSetup {
    ShellSetup.preferred(
      home: context.environment.home, configDirectory: context.environment.configDirectory,
      variables: ProcessInfo.processInfo.environment)
  }

  /// Stops a preview copy from changing what belongs to the real Keynook.
  static func requireReal(_ context: Context, _ what: String) throws {
    guard context.environment.isPreview else { return }
    throw KeynookError(
      "This copy keeps its own keys (\(context.environment.servicePrefix)), so it leaves \(what) to the real Keynook."
    )
  }

  static func setTerminals(_ on: Bool, _ context: Context) throws {
    try requireReal(context, "your shell startup file")
    if on {
      try shell(context).install(executable: context.executable, version: Keynook.version)
    } else {
      for setup in shells(context) { try setup.uninstall() }
    }
  }

  /// Keeps Keynook's shell files current after an upgrade; quick when nothing changed.
  static func refreshShellFiles(_ context: Context) {
    for setup in shells(context) {
      setup.refresh(executable: context.executable, version: Keynook.version)
    }
  }

  /// Writes every key, or `only` these, to `path` in the format its extension names, readable
  /// only by its owner. Refuses to replace a file unless `replace`.
  @discardableResult
  static func export(
    _ context: Context, to path: String, only: [KeyName]? = nil, replace: Bool = false
  ) throws -> Int {
    let names = try only ?? context.vault.names()
    guard !names.isEmpty else { throw KeynookError("There are no keys to export.") }
    let entries = try names.map { (name: $0, value: try context.vault.value(of: $0)) }
    let url = URL(filePath: (path as NSString).expandingTildeInPath)
    let file = url.path(percentEncoded: false)
    if FileManager.default.fileExists(atPath: file) && !replace {
      throw KeynookError(
        "\(path) already exists.", hint: "Choose another name, or pass --force to replace it.")
    }
    let text = KeyFileFormat.of(path: file).render(entries)
    do {
      try? FileManager.default.removeItem(at: url)
      // Created readable only by its owner before any value is written into it.
      guard
        FileManager.default.createFile(
          atPath: file, contents: nil, attributes: [.posixPermissions: 0o600])
      else { throw KeynookError("Couldn't create \(path).") }
      try Data(text.utf8).write(to: url)
    } catch let error as KeynookError {
      throw error
    } catch {
      throw KeynookError("Couldn't write \(path): \(error.localizedDescription)")
    }
    return entries.count
  }

  /// Removes everything Keynook added or changed, then the program, and says what it did.
  /// Each step goes on when one before it fails, and the failures are reported.
  static func uninstall(_ context: Context) -> (done: [String], problems: [String]) {
    var done: [String] = []
    var problems: [String] = []
    let preview = context.environment.isPreview
    func step(_ what: String, _ body: () throws -> String?) {
      do {
        if let line = try body() { done.append(line) }
      } catch {
        problems.append("\(what): \(KeynookError.wrapping(error).message)")
      }
    }
    step("Login item") {
      guard !preview else { return nil }
      return try context.agent.uninstall() ? "Removed the login item." : nil
    }
    for setup in preview ? [] : shells(context) {
      step(setup.display(setup.file)) {
        let changed = try setup.uninstall()
        let left = ShellSetup.handWrittenLines(
          in: (try? String(contentsOf: setup.file.resolvingSymlinksInPath(), encoding: .utf8)) ?? ""
        )
        if !left.isEmpty {
          problems.append(
            "\(setup.display(setup.file)) still runs keynook on a line you wrote; delete it: \(left[0])"
          )
        }
        return changed ? "Removed Keynook's line from \(setup.display(setup.file))." : nil
      }
    }
    step("Keys") {
      let registered = (try? context.vault.names()) ?? []
      var names = Set(registered.map(\.rawValue))
      // Items left in the Keychain without a registry entry go too, and names a profile gave
      // apps.
      names.formUnion((try? context.vault.store.storedNames()) ?? [])
      names.formUnion(
        OverrideLog(directory: context.environment.configDirectory).load().map(\.rawValue))
      var removed = 0
      for raw in names.sorted() {
        guard let name = try? KeyName(raw) else { continue }
        try? context.vault.session.unset(name)
        if (try? context.vault.store.removeValue(for: name)) == true { removed += 1 }
      }
      return removed == 0
        ? nil
        : "Deleted \(removed == 1 ? "1 key" : "\(removed) keys") from the Keychain and from apps."
    }
    step("Settings") {
      var removed = false
      for url in [context.environment.configDirectory, context.agent.logFile]
      where FileManager.default.fileExists(atPath: url.path(percentEncoded: false)) {
        try FileManager.default.removeItem(at: url)
        removed = true
      }
      return removed ? "Removed Keynook's settings, log and shell files." : nil
    }
    step("Program") {
      guard !preview else {
        return
          "Left the program, your shell and the login item: this copy (\(context.environment.servicePrefix)) is a preview."
      }
      switch Installation.of(executable: URL(filePath: context.executable)) {
      case .homebrew(let brew):
        try removeWithHomebrew(brew)
        return "Uninstalled keynook with Homebrew."
      case .manual(let binary):
        try FileManager.default.removeItem(at: binary)
        return "Deleted \(binary.path(percentEncoded: false))."
      }
    }
    return (done, problems)
  }

  /// brew uninstall and cleanup, and the tap when nothing else installed comes from it.
  private static func removeWithHomebrew(_ brew: String) throws {
    let runner = SystemCommandRunner()
    let environment = ["HOMEBREW_NO_AUTO_UPDATE=1", "HOMEBREW_NO_ENV_HINTS=1"]
    func brewRun(_ arguments: [String]) throws -> ProcessResult {
      try runner.run("/usr/bin/env", environment + [brew] + arguments, input: nil)
    }
    let result = try brewRun(["uninstall", "--formula", "keynook"])
    guard result.status == 0 else {
      throw KeynookError("brew uninstall keynook failed: \(result.stderrText)")
    }
    _ = try? brewRun(["cleanup", "--prune=all", "keynook"])
    let tap = "tyldra/tools"
    guard let listed = try? brewRun(["info", "--json=v2", "--installed"]), listed.status == 0,
      let info = try? JSONSerialization.jsonObject(with: listed.stdout) as? [String: Any]
    else { return }
    let installed =
      ((info["formulae"] as? [[String: Any]]) ?? []) + ((info["casks"] as? [[String: Any]]) ?? [])
    if !installed.contains(where: { ($0["tap"] as? String) == tap }) {
      _ = try? brewRun(["untap", tap])
    }
  }
}

struct Setup: ParsableCommand {
  static let configuration = CommandConfiguration(
    abstract: "Connect Keynook to your terminals and to apps.",
    discussion: """
      Adds one marked line to your shell's startup file (~/.zshrc, or ~/.bash_profile for \
      bash) that loads Keynook's own shell file, and installs the login item that gives your \
      keys to apps at each login. The full-screen view offers the same the first time it \
      opens, and its Settings turn either one off.
      """)

  @Flag(help: "Leave terminals as they are.")
  var noTerminals = false

  @Flag(help: "Leave apps as they are.")
  var noApps = false

  func run() throws {
    let context = Context.current()
    if !noTerminals {
      try Lifecycle.setTerminals(true, context)
      let file = Lifecycle.shell(context)
      print(
        "Terminals: new ones get your keys (\(file.display(file.file)) loads \(file.display(file.script)))."
      )
    }
    if !noApps {
      try Lifecycle.requireReal(context, "the login item")
      try context.agent.install(executable: context.executable)
      print("Apps: the ones you open after login get your keys.")
    }
    var preferences = PreferenceStore(directory: context.environment.configDirectory).load()
    preferences.setupOffered = true
    try PreferenceStore(directory: context.environment.configDirectory).save(preferences)
  }
}

struct UninstallKeynook: ParsableCommand {
  static let configuration = CommandConfiguration(
    commandName: "uninstall",
    abstract: "Remove everything Keynook added or changed, your keys included, and Keynook.",
    discussion: """
      Deletes your keys from the Keychain and from apps, Keynook's line in your shell startup \
      file, the login item, its settings and log, and the keynook program (with brew \
      uninstall when Homebrew installed it). Deleted keys can't be brought back: keynook \
      export keys.env saves them first.
      """)

  @Flag(name: .shortAndLong, help: "Don't ask first.")
  var yes = false

  func run() throws {
    let context = Context.current()
    if !yes {
      guard Terminal.isTerminal(STDIN_FILENO) else {
        throw ValidationError("Pass --yes to uninstall without a terminal to ask in.")
      }
      let count = (try? context.vault.names().count) ?? 0
      Terminal.say(
        "This deletes \(count == 1 ? "your key" : "your \(count) keys") and everything else Keynook added, then keynook itself."
      )
      Terminal.say("Save them first with: keynook export keys.env")
      guard Terminal.confirm("Uninstall Keynook?") else {
        Terminal.say("Nothing was changed.")
        return
      }
    }
    Lifecycle.report(Lifecycle.uninstall(context))
  }
}

struct Export: ParsableCommand {
  static let configuration = CommandConfiguration(
    abstract: "Write your keys to a .env, .json or .csv file, for a backup or another tool.",
    discussion: """
      The extension picks the format: .json for {"NAME": "value"}, .csv for name,value rows, \
      anything else NAME='value' lines. The file holds values in plain text and is created \
      readable only by you; delete it when you're done. keynook import reads all three.

        keynook export keys.env
        keynook export backup.json --only OPENAI_API_KEY
      """)

  @Argument(help: "The file to write.", completion: .file())
  var file: String

  @Option(
    name: .customLong("only"), help: "Export only this key. Repeat it for more.",
    completion: .custom(completeKeyNames))
  var only: [String] = []

  @Flag(help: "Replace the file if it exists.")
  var force = false

  func run() throws {
    let context = Context.current()
    let names = only.isEmpty ? nil : try only.map(keyName)
    let count = try Lifecycle.export(context, to: file, only: names, replace: force)
    Terminal.say(
      "Exported \(count == 1 ? "1 key" : "\(count) keys") to \(file). The values are in plain text there: keep it safe, and delete it when you're done."
    )
  }
}

extension Lifecycle {
  static func report(_ result: (done: [String], problems: [String])) {
    for line in result.done { print(line) }
    for problem in result.problems { Terminal.warn(problem) }
    if result.problems.isEmpty {
      print(
        "Keynook is uninstalled. Open terminals and running apps keep keys they already had until they restart."
      )
    }
  }
}

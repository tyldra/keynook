import AppKit
// Public because Keynook adds ExpressibleByArgument conformances to public KeynookCore types.
public import ArgumentParser
import Foundation
import KeynookCore

/// Stops a value from reaching the terminal's scrollback unless the person asked for it.
private func requireSafeOutput(reveal: Bool, example: String) throws {
  guard reveal || !Terminal.isTerminal(STDOUT_FILENO) else {
    throw KeynookError(
      "Keynook doesn't print secrets to the terminal unless you ask.",
      hint: "Use it in a pipe or $(\(example)), or add --reveal to show it here.")
  }
}

struct Get: ParsableCommand {
  static let configuration = CommandConfiguration(
    abstract: "Print one key's value, for scripts: $(keynook get NAME).")

  @Argument(help: "The key to print.", completion: .custom(completeKeyNames))
  var name: String

  @Flag(help: "Print the value even when the output is the terminal.")
  var reveal = false

  func run() throws {
    let name = try keyName(name)
    try requireSafeOutput(reveal: reveal, example: "keynook get \(name)")
    let context = Context.current()
    let value = try context.vault.value(of: name)
    print(value.exposed)
  }
}

struct Copy: ParsableCommand {
  static let configuration = CommandConfiguration(
    abstract: "Copy a key's value to the clipboard, and clear it again after a while.",
    discussion: """
      The copy is marked as concealed, so clipboard managers that honour the marker don't keep \
      it in their history.
      """)

  @Argument(help: "The key to copy.", completion: .custom(completeKeyNames))
  var name: String

  @Option(
    help:
      "Seconds until the clipboard is cleared; 0 leaves it. Default: the Settings timer, 45 s unless changed."
  )
  var clearAfter: Int?

  func validate() throws {
    guard (clearAfter ?? 0) >= 0 else {
      throw ValidationError("--clear-after can't be negative.")
    }
  }

  func run() throws {
    let name = try keyName(name)
    let context = Context.current()
    let clearAfter =
      self.clearAfter
      ?? PreferenceStore(directory: context.environment.configDirectory).load().clipboardSeconds
    let value = try context.vault.value(of: name)
    let changeCount = Clipboard.copyConcealed(value.exposed)
    guard clearAfter > 0 else {
      Terminal.say("Copied \(name).")
      return
    }
    try Clipboard.scheduleClear(
      executable: context.executable, changeCount: changeCount, after: clearAfter)
    Terminal.say("Copied \(name). The clipboard clears in \(clearAfter) seconds.")
  }
}

/// Runs after `copy` exits and clears the clipboard, unless something else was copied since.
struct ClearClipboard: ParsableCommand {
  static let configuration = CommandConfiguration(
    commandName: "__clear-clipboard", shouldDisplay: false)

  @Option var changeCount: Int
  @Option var after: Int

  func run() throws {
    // Closing the terminal shouldn't leave the value on the clipboard.
    signal(SIGHUP, SIG_IGN)
    sleep(UInt32(max(after, 0)))
    let pasteboard = NSPasteboard.general
    if pasteboard.changeCount == changeCount { pasteboard.clearContents() }
  }
}

enum Clipboard {
  /// The markers clipboard managers read to leave an item out of their history
  /// (nspasteboard.org).
  private static let concealed = NSPasteboard.PasteboardType("org.nspasteboard.ConcealedType")
  private static let transient = NSPasteboard.PasteboardType("org.nspasteboard.TransientType")

  /// Copies `text` to this Mac's clipboard only, never to other devices through Universal
  /// Clipboard, and returns the clipboard's change count after the copy.
  static func copyConcealed(_ text: String) -> Int {
    let pasteboard = NSPasteboard.general
    pasteboard.prepareForNewContents(with: .currentHostOnly)
    pasteboard.setString(text, forType: .string)
    pasteboard.setString("", forType: concealed)
    pasteboard.setString("", forType: transient)
    return pasteboard.changeCount
  }

  static func scheduleClear(executable: String, changeCount: Int, after seconds: Int) throws {
    let process = Process()
    process.executableURL = URL(filePath: executable)
    process.arguments = [
      "__clear-clipboard", "--change-count", String(changeCount), "--after", String(seconds),
    ]
    process.standardInput = FileHandle.nullDevice
    process.standardOutput = FileHandle.nullDevice
    process.standardError = FileHandle.nullDevice
    do {
      try process.run()
    } catch {
      throw KeynookError(
        "Copied, but couldn't schedule clearing the clipboard: \(error.localizedDescription)")
    }
  }
}

struct Run: ParsableCommand {
  static let configuration = CommandConfiguration(
    abstract: "Run one command with your keys in its environment.",
    discussion: """
      Keynook reads the keys from the Keychain as the command starts, so it gets the current \
      values even where no shell loaded them, like cron jobs and editor tasks. Without --only it \
      passes the keys your shells get; an on-demand key goes only to a command that names it.

      In a project you allowed, it also passes the names the project's .keynook lists, filled \
      for the profile that's on. --profile prod fills NAME from NAME_PROD for this command, in \
      a project or not.

        keynook run -- npm start
        keynook run --only OPENAI_API_KEY -- python app.py
        keynook run --profile prod -- npm run deploy
      """)

  @Option(
    name: .customLong("only"), help: "Pass only this key. Repeat it for more.",
    completion: .custom(completeKeyNames))
  var only: [String] = []

  @Option(help: "Fill each NAME from NAME_PROFILE, like prod. Overrides the project's profile.")
  var profile: String?

  @Flag(help: "Leave out the names the project here lists.")
  var noProject = false

  @Argument(parsing: .captureForPassthrough, help: "The command and its arguments, after --.")
  var command: [String] = []

  func run() throws {
    let arguments = command.first == "--" ? Array(command.dropFirst()) : command
    guard let program = arguments.first else {
      throw ValidationError("Name a command to run, like: keynook run -- npm start")
    }
    let context = Context.current()
    let vault = context.vault
    let names = only.isEmpty ? try vault.shellNames() : try only.map(keyName)
    for name in names { try vault.requireRegistered(name) }
    var passed: [KeyName] = []
    for lookup in vault.lookUp(names) {
      switch lookup.result {
      case .found(let value):
        passed.append(lookup.name)
        // SAFETY: setenv copies both strings into the environment.
        guard unsafe setenv(lookup.name.rawValue, value.exposed, 1) == 0 else {
          throw KeynookError(
            "Couldn't pass \(lookup.name) to the command: \(lastSystemErrorMessage)")
        }
      case .missing: Terminal.warn("\(lookup.name) has no value in the Keychain; not passed.")
      case .failed(let error): throw error
      }
    }
    // The project's names and the profile's, filled after the rest so they win.
    let additions = try ActiveProfile.current(
      context, chosen: profile, useProject: !noProject, warn: true
    ).additions(vault, warn: true)
    let filled = vault.lookUp(additions.map(\.key))
    for (addition, lookup) in zip(additions, filled) {
      switch lookup.result {
      case .found(let value):
        // SAFETY: setenv copies both strings into the environment.
        guard unsafe setenv(addition.variable.rawValue, value.exposed, 1) == 0 else {
          throw KeynookError(
            "Couldn't pass \(addition.variable) to the command: \(lastSystemErrorMessage)")
        }
      case .missing:
        Terminal.warn(
          "\(addition.key) has no value in the Keychain; \(addition.variable) not passed.")
      case .failed(let error): throw error
      }
    }
    // SAFETY: each strdup copy stays alive until execvp replaces the process; on failure the
    // process exits right after, so the copies are never freed and never dangle.
    let argv = unsafe arguments.map { unsafe strdup($0) } + [nil]
    ProcessHardening.restore()
    _ = unsafe execvp(program, argv)
    // execvp only returns on failure.
    let reason = lastSystemErrorMessage
    Terminal.say("keynook: couldn't run \(program): \(reason)")
    throw ExitCode(errno == ENOENT ? 127 : 126)
  }
}

extension EnvFormat: ExpressibleByArgument {}

struct Env: ParsableCommand {
  static let configuration = CommandConfiguration(
    abstract: "Write your keys as shell exports, a .env file or JSON.",
    discussion: """
      eval "$(keynook env)" loads them into the current shell; keynook env --format dotenv > .env \
      writes a file. Without --only it writes the keys your shells get. A key with no value is \
      left out with a warning, and the exit status is 1.
      """)

  @Option(help: "sh, dotenv or json.")
  var format: EnvFormat = .sh

  @Option(
    name: .customLong("only"), help: "Write only this key. Repeat it for more.",
    completion: .custom(completeKeyNames))
  var only: [String] = []

  @Flag(help: "Write to the terminal too.")
  var reveal = false

  @Option(help: "Also write each NAME filled from NAME_PROFILE, like prod.")
  var profile: String?

  @Flag(help: "Also write the names the allowed project here lists. Terminals load keys with this.")
  var project = false

  func run() throws {
    try requireSafeOutput(reveal: reveal, example: "keynook env")
    let context = Context.current()
    let vault = context.vault
    let names = only.isEmpty ? try vault.shellNames() : try only.map(keyName)
    for name in names { try vault.requireRegistered(name) }
    var entries: [(name: KeyName, value: SecretValue)] = []
    var complete = true
    for lookup in vault.lookUp(names) {
      switch lookup.result {
      case .found(let value):
        entries.append((lookup.name, value))
      case .missing:
        complete = false
        Terminal.warn("\(lookup.name) has no value in the Keychain; left out.")
      case .failed(let error):
        complete = false
        Terminal.warn(error.message)
      }
    }
    if project || profile != nil {
      let additions = try ActiveProfile.current(
        context, chosen: profile, useProject: project, warn: true
      ).additions(vault, warn: true)
      for (addition, lookup) in zip(additions, vault.lookUp(additions.map(\.key))) {
        switch lookup.result {
        case .found(let value):
          entries.removeAll { $0.name == addition.variable }
          entries.append((addition.variable, value))
        case .missing:
          complete = false
          Terminal.warn(
            "\(addition.key) has no value in the Keychain; \(addition.variable) left out.")
        case .failed(let error):
          complete = false
          Terminal.warn(error.message)
        }
      }
    }
    print(format.render(entries), terminator: "")
    if !complete { throw ExitCode.failure }
  }
}

// Public because Keynook adds ExpressibleByArgument conformances to public KeynookCore types.
public import ArgumentParser
import Foundation
import KeynookCore

extension Shell: ExpressibleByArgument {}

struct Init: ParsableCommand {
  static let configuration = CommandConfiguration(
    abstract: "Print the shell code that loads your keys into every shell.",
    discussion: """
      Add this line to ~/.zshrc (or eval "$(keynook init bash)" to ~/.bashrc):

        eval "$(keynook init zsh)"

      Each new shell then exports your keys, and keynook add, set, rename and remove update the \
      shell you run them in.
      """)

  @Argument(help: "zsh or bash.")
  var shell: Shell

  func run() {
    print(shell.integration(executable: Context.current().executable), terminator: "")
  }
}

struct Publish: ParsableCommand {
  static let configuration = CommandConfiguration(
    abstract: "Give every key to the login session, so apps you open next get them.",
    discussion:
      "The login agent runs this at each login. Apps already running keep the values they started with.",
    aliases: ["load"])

  @Flag(help: "Print only problems.")
  var quiet = false

  func run() throws {
    let context = Context.current()
    let results = try context.vault.publishAll()
    context.recordAccess(
      .publish, keys: results.filter { $0.outcome == .published }.map(\.name))
    var published = 0
    var problems = 0
    for result in results {
      switch result.outcome {
      case .published: published += 1
      case .keptOutOfApps: break
      case .missing:
        problems += 1
        Terminal.warn("\(result.name) has no value in the Keychain; not published.")
      case .failed(let error):
        problems += 1
        Terminal.warn("\(result.name): \(error.message)")
      }
    }
    if !quiet {
      let keys = published == 1 ? "1 key" : "\(published) keys"
      Terminal.say("Published \(keys). Apps you open from now on get them.")
    }
    // The login agent runs publish --quiet at each login: also the moment to look for a new
    // version, and to install it when automatic updates are on.
    if quiet, !Updates.isDisabled {
      do {
        try Updates.checkNow(install: true)
      } catch {
        Terminal.warn(KeynookError.wrapping(error).message)
      }
    }
    if problems > 0 { throw ExitCode.failure }
  }
}

struct Doctor: ParsableCommand {
  static let configuration = CommandConfiguration(
    abstract:
      "Check every step from the Keychain to your shell and apps, and say how to fix each problem.")

  func run() throws {
    let checks = makeDoctor(Context.current()).run()
    let width = checks.map(\.title.count).max() ?? 0
    for check in checks {
      let mark =
        switch check.level {
        case .ok: Terminal.styled("✓", .green)
        case .warning: Terminal.styled("!", .yellow)
        case .failure: Terminal.styled("✗", .red)
        }
      let title = check.title.padding(toLength: width, withPad: " ", startingAt: 0)
      print("\(mark) \(Terminal.styled(title, .bold))  \(check.summary)")
      if let fix = check.fix {
        let indent = String(repeating: " ", count: width + 4)
        print(indent + Terminal.styled("fix: \(fix)", .dim))
      }
    }
    if checks.contains(where: { $0.level == .failure }) { throw ExitCode.failure }
  }
}

/// The checks keynook doctor and the full-screen view run, for this process's environment.
func makeDoctor(_ context: Context) -> KeynookCore.Doctor {
  let variables = ProcessInfo.processInfo.environment
  return KeynookCore.Doctor(
    vault: context.vault, agent: context.agent, environment: context.environment,
    executable: context.executable, shell: variables["KEYNOOK_SHELL"],
    plainText: PlainTextScan(
      files: PlainTextScan.startupFiles(home: context.environment.home, variables: variables)))
}

struct Agent: ParsableCommand {
  static let configuration = CommandConfiguration(
    abstract: "Manage the login agent that gives your keys to apps at each login.",
    subcommands: [Install.self, Uninstall.self, Status.self],
    defaultSubcommand: Status.self)

  struct Install: ParsableCommand {
    static let configuration = CommandConfiguration(
      abstract: "Install the login agent and run it now.")

    func run() throws {
      let context = Context.current()
      if ["/.build/", "/DerivedData/"].contains(where: context.executable.contains) {
        throw KeynookError(
          "This keynook is a build output (\(context.executable)); the agent would break on the next build.",
          hint: "Install it with ./scripts/install.sh, then run: ~/.local/bin/keynook agent install"
        )
      }
      try context.agent.install(executable: context.executable)
      Terminal.say(
        "Installed. At each login, \(context.environment.display(context.agent.plistFile)) publishes your keys to apps."
      )
    }
  }

  struct Uninstall: ParsableCommand {
    static let configuration = CommandConfiguration(abstract: "Remove the login agent.")

    func run() throws {
      let removed = try Context.current().agent.uninstall()
      Terminal.say(
        removed
          ? "Removed. Keys stay in the Keychain; apps get them again after keynook publish."
          : "The login agent wasn't installed.")
    }
  }

  struct Status: ParsableCommand {
    static let configuration = CommandConfiguration(
      abstract: "Show whether the login agent is installed.")

    func run() {
      let context = Context.current()
      switch context.agent.status() {
      case .notInstalled:
        print("Not installed. Install it with: keynook agent install")
      case .installed(let program, let loaded):
        print("Installed: \(context.environment.display(context.agent.plistFile))")
        print("Runs: \(program ?? "unknown")")
        print(loaded ? "Loaded." : "Not loaded. Load it with: keynook agent install")
      }
    }
  }
}

struct Import: ParsableCommand {
  static let configuration = CommandConfiguration(
    abstract: "Add keys from a .env, .json or .csv file, or a shell startup file.",
    discussion: """
      The extension picks the format: .json for {"NAME": "value"} or a list of name and value \
      objects, .csv for name,value rows (a header row may name the columns), anything else \
      NAME=value lines, with or without export. Keys already in Keynook keep their value. The \
      file isn't changed: once keynook list shows the keys, delete it or the values in it.

        keynook import .env
        keynook import keys.json
        keynook import ~/.zshrc --only OPENAI_API_KEY
        op read op://vault/item/env | keynook import -

      Values that need a shell to work out, such as $HOME or $(command), are skipped and named.
      """)

  @Argument(help: "The file to read, or - for standard input.", completion: .file())
  var file: String

  @Option(
    name: .customLong("only"), help: "Import only this key. Repeat it for more.",
    completion: .custom(completeKeyNames))
  var only: [String] = []

  @Option(help: "Where the imported keys go: everywhere, shells or on-demand.")
  var scope: KeyScope = .everywhere

  @Flag(help: "Show what would be imported without changing anything.")
  var dryRun = false

  func run() throws {
    let context = Context.current()
    let text = try readSource()
    let names = only.isEmpty ? nil : try only.map(keyName)
    let format = file == "-" ? KeyFileFormat.dotenv : KeyFileFormat.of(path: file)
    let report = try context.vault.importLines(
      format.parse(text), only: names, scope: scope, dryRun: dryRun)
    let list = { (names: [KeyName]) in names.map(\.rawValue).joined(separator: ", ") }
    if !report.imported.isEmpty {
      print("\(dryRun ? "Would import" : "Imported"): \(list(report.imported))")
    }
    if !report.alreadyInKeynook.isEmpty {
      print("Already in Keynook, kept as they are: \(list(report.alreadyInKeynook))")
    }
    for skipped in report.skipped {
      let subject = skipped.name.map { "\($0) on line \(skipped.line)" } ?? "Line \(skipped.line)"
      Terminal.warn("Skipped \(subject): \(skipped.reason)")
    }
    for name in report.notFound { Terminal.warn("No line sets \(name).") }
    for failure in report.failed { Terminal.warn("\(failure.name): \(failure.error.message)") }
    if report.imported.isEmpty && report.failed.isEmpty {
      print("Nothing to import.")
    } else if !dryRun && file != "-" {
      Terminal.say(
        "\(file) still holds the values. Delete them from it once keynook list shows the keys.")
    }
    if !report.failed.isEmpty || !report.notFound.isEmpty { throw ExitCode.failure }
  }

  private func readSource() throws -> String {
    if file == "-" {
      do {
        return String(decoding: try FileHandle.standardInput.readToEnd() ?? Data(), as: UTF8.self)
      } catch {
        throw KeynookError("Couldn't read standard input: \(error.localizedDescription)")
      }
    }
    let url = URL(filePath: (file as NSString).expandingTildeInPath)
    do {
      return try String(contentsOf: url, encoding: .utf8)
    } catch {
      throw KeynookError("Couldn't read \(file): \(error.localizedDescription)")
    }
  }
}

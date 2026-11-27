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
    let results = try Context.current().vault.publishAll()
    var published = 0
    for result in results {
      switch result.outcome {
      case .published: published += 1
      case .missing: Terminal.warn("\(result.name) has no value in the Keychain; not published.")
      case .failed(let error): Terminal.warn("\(result.name): \(error.message)")
      }
    }
    if !quiet {
      let keys = published == 1 ? "1 key" : "\(published) keys"
      Terminal.say("Published \(keys). Apps you open from now on get them.")
    }
    if published < results.count { throw ExitCode.failure }
  }
}

struct Doctor: ParsableCommand {
  static let configuration = CommandConfiguration(
    abstract:
      "Check every step from the Keychain to your shell and apps, and say how to fix each problem.")

  func run() throws {
    let context = Context.current()
    let home = context.environment.home
    let doctor = KeynookCore.Doctor(
      vault: context.vault, agent: context.agent, environment: context.environment,
      executable: context.executable, shell: ProcessInfo.processInfo.environment["KEYNOOK_SHELL"],
      apienvFiles: [
        home.appending(path: ".config/env/api_env.keys"),
        home.appending(path: "Library/LaunchAgents/com.\(NSUserName()).apienv.plist"),
      ])
    let checks = doctor.run()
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
    abstract: "Copy your keys from apienv into Keynook.",
    discussion: """
      Reads apienv's key list and Keychain items and adds each key to Keynook. apienv's own \
      files and Keychain items are left as they are, so apienv keeps working until you remove it.
      """)

  enum Source: String, ExpressibleByArgument, CaseIterable {
    case apienv
  }

  @Argument(help: "Where to import from: apienv.")
  var source: Source

  @Option(help: "apienv's list of key names.")
  var registry = "~/.config/env/api_env.keys"

  @Option(help: "The start of apienv's Keychain service names.")
  var servicePrefix = "com.\(NSUserName()).apienv"

  @Flag(help: "Show what would be imported without changing anything.")
  var dryRun = false

  func run() throws {
    let context = Context.current()
    let file = URL(filePath: (registry as NSString).expandingTildeInPath)
    guard FileManager.default.fileExists(atPath: file.path(percentEncoded: false)) else {
      throw KeynookError(
        "Couldn't find apienv's key list at \(registry).", hint: "Point to it with --registry.")
    }
    let importer = ApienvImport(
      registry: Registry(file: file), store: KeychainStore(servicePrefix: servicePrefix))
    let report = try importer.run(into: context.vault, dryRun: dryRun)
    let list = { (names: [KeyName]) in names.map(\.rawValue).joined(separator: ", ") }
    if !report.imported.isEmpty {
      print("\(dryRun ? "Would import" : "Imported"): \(list(report.imported))")
    }
    if !report.alreadyInKeynook.isEmpty {
      print("Already in Keynook, skipped: \(list(report.alreadyInKeynook))")
    }
    if !report.missing.isEmpty {
      print("No value in apienv's Keychain, skipped: \(list(report.missing))")
    }
    for problem in report.problems { Terminal.warn("\(registry) \(problem)") }
    for failure in report.failed { Terminal.warn("\(failure.name): \(failure.error.message)") }
    if report.imported.isEmpty && report.failed.isEmpty {
      print("Nothing to import.")
    } else if !dryRun {
      Terminal.say("apienv is unchanged. Run keynook doctor, then remove apienv once it's clean.")
    }
    if !report.failed.isEmpty { throw ExitCode.failure }
  }
}

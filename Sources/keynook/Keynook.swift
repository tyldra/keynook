import ArgumentParser
import Foundation

@main
struct Keynook: ParsableCommand {
  static let version = "0.1.0"

  static let configuration = CommandConfiguration(
    commandName: "keynook",
    abstract: "Keep API keys in the macOS Keychain and hand them to your shells, apps and scripts.",
    discussion: """
      Values live only in your login Keychain. Keynook passes them on three ways:

        Shells    eval "$(keynook init zsh)" in ~/.zshrc exports them in every shell.
        Apps      keynook agent install publishes them at login to the apps you open.
        Commands  keynook run -- <command> starts one command with them.

      Keynook never prints a value unless you ask: get and env write to a pipe or a file, and \
      need --reveal to write to the terminal.
      """,
    version: version,
    subcommands: [ClearClipboard.self],
    groupedSubcommands: [
      CommandGroup(
        name: "Keys", subcommands: [List.self, Add.self, SetValue.self, Rename.self, Remove.self]),
      CommandGroup(name: "Use", subcommands: [Get.self, Copy.self, Run.self, Env.self]),
      CommandGroup(
        name: "Setup",
        subcommands: [Init.self, Agent.self, Publish.self, Doctor.self, Import.self]),
    ],
    defaultSubcommand: List.self
  )

  static func main() {
    // A closed pipe (keynook get NAME | head -c 4) should end the write, not the process.
    signal(SIGPIPE, SIG_IGN)
    main(nil)
  }
}

import ArgumentParser
import Foundation

@main
struct Keynook: ParsableCommand {
  static let version = "0.3.0"

  static let configuration = CommandConfiguration(
    commandName: "keynook",
    abstract: "Keep API keys in the macOS Keychain and hand them to your shells, apps and scripts.",
    discussion: """
      Run keynook on its own for the full-screen manager. Values live only in your login \
      Keychain, and Keynook passes them on three ways:

        Shells    eval "$(keynook init zsh)" in ~/.zshrc exports them in every shell.
        Apps      keynook agent install publishes them at login to the apps you open.
        Commands  keynook run -- <command> starts one command with them.

      A key's scope narrows that: keynook scope NAME shells keeps it out of apps, and \
      keynook scope NAME on-demand gives it only to commands that name it.

      Keynook never prints a value unless you ask: get and env write to a pipe or a file, and \
      need --reveal to write to the terminal.
      """,
    version: version,
    subcommands: [UI.self, ClearClipboard.self, CheckUpdates.self],
    groupedSubcommands: [
      CommandGroup(
        name: "Keys",
        subcommands: [
          List.self, Add.self, SetValue.self, Scope.self, Rename.self, Remove.self, Import.self,
        ]),
      CommandGroup(name: "Use", subcommands: [Get.self, Copy.self, Run.self, Env.self]),
      CommandGroup(
        name: "Setup",
        subcommands: [
          Init.self, Agent.self, Publish.self, Doctor.self, Log.self, Update.self, News.self,
        ]),
    ],
    defaultSubcommand: UI.self
  )

  static func main() {
    // A closed pipe (keynook get NAME | head -c 4) should end the write, not the process.
    signal(SIGPIPE, SIG_IGN)
    ProcessHardening.apply()
    do {
      var command = try parseAsRoot()
      try command.run()
      Updates.afterCommand(command)
    } catch {
      exit(withError: error)
    }
  }
}

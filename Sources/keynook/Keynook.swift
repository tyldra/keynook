import ArgumentParser
import Foundation

@main
struct Keynook: ParsableCommand {
  static let version = "0.6.0"

  static let configuration = CommandConfiguration(
    commandName: "keynook",
    abstract: "Keep API keys in the macOS Keychain and hand them to your shells, apps and scripts.",
    discussion: """
      Run keynook on its own for the full-screen manager. Values live only in your login \
      Keychain, and Keynook passes them on three ways:

        Shells    keynook setup connects new terminals (one marked line in ~/.zshrc).
        Apps      keynook setup also adds a login item that gives them to the apps you open.
        Commands  keynook run -- <command> starts one command with them.
        Projects  a .keynook file lists the names a project reads; keynook allow loads them in
                  its folder, and keynook profile prod fills NAME from NAME_PROD.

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
        name: "Projects",
        subcommands: [ProjectCommand.self, Allow.self, Deny.self, ProfileCommand.self]),
      CommandGroup(
        name: "Setup",
        subcommands: [
          Setup.self, Init.self, Agent.self, Publish.self, Doctor.self, Update.self,
          News.self, Export.self, UninstallKeynook.self,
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
      // After an upgrade, new terminals load this version's shell code.
      if !(command is UninstallKeynook) {
        let context = Context.current()
        Lifecycle.refreshShellFiles(context)
        context.removeOldAccessLog()
      }
      try command.run()
      // Every open terminal loads its keys again at its next command.
      if command is Add || command is SetValue || command is Scope || command is Rename
        || command is Remove || command is Import || command is ProfileCommand
        || command is Allow || command is Deny || command is ProjectCommand.InitProject
        || command is UI
      {
        Context.current().keysChanged()
      }
      // Nothing may write Keynook's files back after an uninstall.
      if !(command is UninstallKeynook) { Updates.afterCommand(command) }
    } catch {
      exit(withError: error)
    }
  }
}

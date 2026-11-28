import ArgumentParser
import Foundation
import KeynookCore
import KeynookTUI

/// The full-screen key manager. Plain keynook opens it in a terminal and lists the keys
/// anywhere else, so scripts that run keynook on its own keep getting the list.
struct UI: ParsableCommand {
  static let configuration = CommandConfiguration(
    commandName: "ui",
    abstract: "Open the full-screen key manager. Plain keynook opens it too.",
    discussion: """
      Move with the arrow keys, press enter to copy a value, and ? for every key. Values never \
      appear on the screen.
      """)

  func run() throws {
    guard KeynookUI.isAvailable else {
      let list = try List.parse([])
      try list.run()
      return
    }
    let context = Context.current()
    let services = ScreenServices(
      vault: context.vault,
      copy: { name, value in
        let changeCount = Clipboard.copyConcealed(value.exposed)
        context.recordAccess(.copy, keys: [name])
        try Clipboard.scheduleClear(
          executable: context.executable, changeCount: changeCount, after: 45)
      },
      checks: { makeDoctor(context).run() },
      readFile: { path in
        let url = URL(filePath: (path as NSString).expandingTildeInPath)
        do {
          return try String(contentsOf: url, encoding: .utf8)
        } catch {
          throw KeynookError("Couldn't read \(path): \(error.localizedDescription)")
        }
      },
      published: { context.recordAccess(.publish, keys: $0) })
    Updates.checkInBackground(executable: context.executable)
    try KeynookUI.run(services: services, announcement: Updates.announcement())
  }
}

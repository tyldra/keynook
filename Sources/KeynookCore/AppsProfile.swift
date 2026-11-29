public import Foundation

/// The names Keynook last gave apps from a profile's keys, in `apps-profile.json`, so a name
/// that only a profile filled leaves the login session when the profile goes off.
public struct OverrideLog: Sendable {
  public let file: URL

  public init(directory: URL) {
    file = directory.appending(path: "apps-profile.json")
  }

  public func load() -> [KeyName] {
    guard let data = try? Data(contentsOf: file),
      let names = try? JSONDecoder().decode([String].self, from: data)
    else { return [] }
    return names.compactMap { try? KeyName($0) }
  }

  func save(_ names: [KeyName]) throws {
    try makePrivateDirectory(file.deletingLastPathComponent())
    try JSONEncoder().encode(names.map(\.rawValue).sorted()).write(to: file, options: [.atomic])
    try FileManager.default.setAttributes(
      [.posixPermissions: 0o600], ofItemAtPath: file.path(percentEncoded: false))
  }
}

/// A file Keynook rewrites whenever keys or profiles change, so every open terminal notices
/// at its next command and loads its keys again.
public struct ChangeStamp: Sendable {
  public let file: URL

  public init(directory: URL) {
    file = directory.appending(path: "changed")
  }

  public func bump() {
    try? makePrivateDirectory(file.deletingLastPathComponent())
    try? Data((UUID().uuidString + "\n").utf8).write(to: file, options: [.atomic])
  }
}

import Foundation

/// Makes `directory` exist and be readable only by its owner: created as 0700, and tightened to
/// 0700 when it already exists with access for the group or others. A symbolic link is left as
/// it is.
func makePrivateDirectory(_ directory: URL) throws {
  let fileManager = FileManager.default
  let path = directory.path(percentEncoded: false)
  if !fileManager.fileExists(atPath: path) {
    try fileManager.createDirectory(
      at: directory, withIntermediateDirectories: true, attributes: [.posixPermissions: 0o700])
    return
  }
  let attributes = try fileManager.attributesOfItem(atPath: path)
  guard attributes[.type] as? FileAttributeType == .typeDirectory,
    let mode = (attributes[.posixPermissions] as? NSNumber)?.intValue, mode & 0o077 != 0
  else { return }
  try fileManager.setAttributes([.posixPermissions: 0o700], ofItemAtPath: path)
}

/// Makes `file` exist, empty if new, and be readable only by its owner.
func makePrivateFile(_ file: URL) throws {
  let fileManager = FileManager.default
  let path = file.path(percentEncoded: false)
  if !fileManager.fileExists(atPath: path) {
    guard
      fileManager.createFile(atPath: path, contents: nil, attributes: [.posixPermissions: 0o600])
    else { throw CocoaError(.fileWriteUnknown) }
    return
  }
  try fileManager.setAttributes([.posixPermissions: 0o600], ofItemAtPath: path)
}

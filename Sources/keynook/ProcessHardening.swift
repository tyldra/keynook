import Foundation

/// Settings that keep values held in this process from being written to disk by the system.
///
/// `keynook run` puts the original settings back before it starts the command, so the command
/// runs as if Keynook weren't there.
enum ProcessHardening {
  private nonisolated(unsafe) static var savedCoreLimit = rlimit()
  private nonisolated(unsafe) static var savedMask: mode_t = 0

  /// No core dump, which would hold every value read so far, and no file anyone else can read.
  static func apply() {
    // SAFETY: getrlimit and setrlimit only read and write the rlimit values passed by
    // reference for the duration of the call. Runs once, before anything else, on the main
    // thread.
    unsafe getrlimit(RLIMIT_CORE, &savedCoreLimit)
    var noCore = unsafe savedCoreLimit
    noCore.rlim_cur = 0
    _ = unsafe setrlimit(RLIMIT_CORE, &noCore)
    unsafe savedMask = umask(0o077)
  }

  /// Puts back the core dump limit and file mask the process started with.
  static func restore() {
    // SAFETY: as in apply; called once, on the main thread, just before exec.
    var limit = unsafe savedCoreLimit
    _ = unsafe setrlimit(RLIMIT_CORE, &limit)
    unsafe umask(savedMask)
  }
}

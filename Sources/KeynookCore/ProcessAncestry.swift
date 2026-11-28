import Darwin

/// The programs that started this process, read from the kernel's process table.
public enum ProcessAncestry {
  /// The parent first, then its parent, up to the first app, so the chain ends at what a
  /// person opened: zsh ← login ← Terminal. At most `limit` programs. The chain stops at
  /// launchd, which is listed only when it is the direct parent, as it is for the login agent.
  public static func callers(limit: Int = 8) -> [Program] {
    var programs: [Program] = []
    var pid = getppid()
    while programs.count < limit {
      if pid <= 1 {
        if programs.isEmpty, pid == 1 { programs.append(Program(path: "/sbin/launchd")) }
        break
      }
      guard let path = path(of: pid) else { break }
      programs.append(Program(path: path))
      if path.contains(".app/") { break }
      guard let parent = parent(of: pid), parent != pid else { break }
      pid = parent
    }
    return programs
  }

  /// The executable a process runs, or nil when it has gone or can't be read.
  static func path(of pid: pid_t) -> String? {
    // PROC_PIDPATHINFO_MAXSIZE, which Swift doesn't import.
    var buffer = [CChar](repeating: 0, count: 4 * Int(MAXPATHLEN))
    // SAFETY: proc_pidpath writes at most buffer.count bytes into the array's own storage.
    let length = buffer.withUnsafeMutableBufferPointer {
      unsafe proc_pidpath(pid, $0.baseAddress, UInt32($0.count))
    }
    guard length > 0 else { return nil }
    return String(decoding: buffer.prefix(Int(length)).map { UInt8(bitPattern: $0) }, as: UTF8.self)
  }

  /// The process that started `pid`.
  static func parent(of pid: pid_t) -> pid_t? {
    // SAFETY: kinfo_proc holds C pointers, which make the type unsafe; it is only a buffer here
    // and none of its pointers is read.
    var info = unsafe kinfo_proc()
    var size = unsafe MemoryLayout<kinfo_proc>.stride
    var name: [Int32] = [CTL_KERN, KERN_PROC, KERN_PROC_PID, pid]
    // SAFETY: sysctl reads the four-part name from the array and writes at most `size` bytes,
    // one kinfo_proc, into the local variable.
    let status = unsafe sysctl(&name, 4, &info, &size, nil, 0)
    guard status == 0, size > 0 else { return nil }
    // SAFETY: reads a plain integer field of the filled-in struct.
    return unsafe info.kp_eproc.e_ppid
  }
}

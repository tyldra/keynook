public import Foundation
import Synchronization

/// The result of a finished child process.
public struct ProcessResult: Sendable {
  public let status: Int32
  public let stdout: Data
  public let stderr: Data

  public init(status: Int32, stdout: Data = Data(), stderr: Data = Data()) {
    self.status = status
    self.stdout = stdout
    self.stderr = stderr
  }

  public var stdoutText: String { String(decoding: stdout, as: UTF8.self) }

  public var stderrText: String {
    String(decoding: stderr, as: UTF8.self).trimmingCharacters(in: .whitespacesAndNewlines)
  }
}

/// Runs the system tools Keynook drives (`security`, `launchctl`), so tests can
/// replace them.
public protocol CommandRunner: Sendable {
  func run(_ executable: String, _ arguments: [String], input: Data?) throws -> ProcessResult
}

public struct SystemCommandRunner: CommandRunner {
  public init() {}

  public func run(_ executable: String, _ arguments: [String], input: Data?) throws -> ProcessResult
  {
    let process = Process()
    process.executableURL = URL(filePath: executable)
    process.arguments = arguments
    let output = Pipe()
    let errors = Pipe()
    let feed = input == nil ? nil : Pipe()
    process.standardOutput = output
    process.standardError = errors
    process.standardInput = feed ?? FileHandle.nullDevice
    do {
      try process.run()
    } catch {
      throw KeynookError("Couldn't start \(executable): \(error.localizedDescription)")
    }

    // Drain stderr on a thread of its own so a chatty child can't fill one pipe while this
    // thread waits on the other. A dedicated thread rather than a dispatch queue, because a
    // caller that blocks every pooled thread in this method would leave a queued read no thread
    // to run on.
    let collected = CollectedData()
    let errorReader = errors.fileHandleForReading
    let drained = DispatchSemaphore(value: 0)
    Thread.detachNewThread {
      // Only diagnostic text is lost if stderr can't be read; the exit status still reports
      // the failure.
      collected.store((try? errorReader.readToEnd()) ?? Data())
      drained.signal()
    }
    if let feed, let input {
      let writer = feed.fileHandleForWriting
      // A child that exits before reading everything closes the pipe; its exit status reports
      // the failure, so the write error adds nothing.
      try? writer.write(contentsOf: input)
      try? writer.close()
    }
    let stdout = Result { try output.fileHandleForReading.readToEnd() ?? Data() }
    process.waitUntilExit()
    drained.wait()
    switch stdout {
    case .success(let data):
      return ProcessResult(status: process.terminationStatus, stdout: data, stderr: collected.data)
    case .failure(let error):
      throw KeynookError("Couldn't read the output of \(executable): \(error.localizedDescription)")
    }
  }
}

private final class CollectedData: Sendable {
  private let storage = Mutex(Data())

  func store(_ data: Data) { storage.withLock { $0 = data } }
  var data: Data { storage.withLock { $0 } }
}

/// Maps `items` on several threads at once and keeps their order. Keynook uses it to read
/// many Keychain items, each of which costs a `security` process.
func concurrentMap<Item: Sendable, Output: Sendable>(
  _ items: [Item], _ transform: @Sendable (Item) -> Output
) -> [Output] {
  let results = Mutex<[Output?]>(Array(repeating: nil, count: items.count))
  DispatchQueue.concurrentPerform(iterations: items.count) { index in
    let output = transform(items[index])
    results.withLock { $0[index] = output }
  }
  return results.withLock { $0.compactMap { $0 } }
}

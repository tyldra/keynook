import Foundation

/// The C library's message for the current `errno`, such as "No such file or directory".
public var lastSystemErrorMessage: String {
  // SAFETY: strerror returns a pointer to a NUL-terminated message owned by the C library;
  // String(cString:) copies it at once, before another call can change it.
  unsafe String(cString: strerror(errno))
}

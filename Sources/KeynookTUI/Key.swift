/// A key press, or a paste, read from the terminal.
public enum Key: Equatable, Sendable {
  case character(Character)
  /// Text pasted in one go; terminals mark it with bracketed paste.
  case paste(String)
  case enter
  case escape
  case backspace
  case delete
  case tab
  case up
  case down
  case left
  case right
  case home
  case end
  case pageUp
  case pageDown
  /// Control plus a letter, such as control("c").
  case control(Character)
}

/// Turns the bytes a terminal sends in raw mode into keys. A sequence split across two reads
/// is held until the rest arrives; a pasted block may span many reads.
public struct KeyDecoder: Sendable {
  private var pending: [UInt8] = []
  private var pasted: [UInt8]?

  public init() {}

  public mutating func decode(_ input: [UInt8]) -> [Key] {
    let bytes = pending + input
    pending = []
    var keys: [Key] = []
    var index = 0
    while index < bytes.count {
      if pasted != nil {
        if let end = Self.find(Self.pasteEnd, in: bytes, from: index) {
          pasted! += bytes[index..<end]
          keys.append(.paste(String(decoding: pasted!, as: UTF8.self)))
          pasted = nil
          index = end + Self.pasteEnd.count
        } else {
          // Keep a possible start of the end marker for the next read.
          let keep = min(Self.pasteEnd.count - 1, bytes.count - index)
          pasted! += bytes[index..<(bytes.count - keep)]
          pending = Array(bytes[(bytes.count - keep)...])
          index = bytes.count
        }
        continue
      }
      let byte = bytes[index]
      switch byte {
      case 0x1B:
        guard index + 1 < bytes.count else {
          keys.append(.escape)
          index += 1
          continue
        }
        let next = bytes[index + 1]
        guard next == UInt8(ascii: "[") || next == UInt8(ascii: "O") else {
          // Escape followed by something else: an Alt combination, read as escape.
          keys.append(.escape)
          index += 1
          continue
        }
        var end = index + 2
        while end < bytes.count, !(0x40...0x7E).contains(bytes[end]) { end += 1 }
        guard end < bytes.count else {
          pending = Array(bytes[index...])
          index = bytes.count
          continue
        }
        let parameter = String(decoding: bytes[(index + 2)..<end], as: UTF8.self)
        switch (bytes[end], parameter) {
        case (UInt8(ascii: "A"), _): keys.append(.up)
        case (UInt8(ascii: "B"), _): keys.append(.down)
        case (UInt8(ascii: "C"), _): keys.append(.right)
        case (UInt8(ascii: "D"), _): keys.append(.left)
        case (UInt8(ascii: "H"), _): keys.append(.home)
        case (UInt8(ascii: "F"), _): keys.append(.end)
        case (UInt8(ascii: "~"), "1"), (UInt8(ascii: "~"), "7"): keys.append(.home)
        case (UInt8(ascii: "~"), "4"), (UInt8(ascii: "~"), "8"): keys.append(.end)
        case (UInt8(ascii: "~"), "3"): keys.append(.delete)
        case (UInt8(ascii: "~"), "5"): keys.append(.pageUp)
        case (UInt8(ascii: "~"), "6"): keys.append(.pageDown)
        case (UInt8(ascii: "~"), "200"): pasted = []
        default: break
        }
        index = end + 1
      case 0x0D, 0x0A:
        keys.append(.enter)
        index += 1
      case 0x7F, 0x08:
        keys.append(.backspace)
        index += 1
      case 0x09:
        keys.append(.tab)
        index += 1
      case 0x01...0x1A:
        keys.append(.control(Character(Unicode.Scalar(byte + 0x60))))
        index += 1
      case 0x00...0x1F:
        index += 1
      default:
        let length =
          switch byte {
          case 0xF0...: 4
          case 0xE0...: 3
          case 0xC0...: 2
          default: 1
          }
        guard index + length <= bytes.count else {
          pending = Array(bytes[index...])
          index = bytes.count
          continue
        }
        let text = String(decoding: bytes[index..<(index + length)], as: UTF8.self)
        if let character = text.first { keys.append(.character(character)) }
        index += length
      }
    }
    return keys
  }

  private static let pasteEnd = Array("\u{1B}[201~".utf8)

  private static func find(_ needle: [UInt8], in bytes: [UInt8], from start: Int) -> Int? {
    guard bytes.count - start >= needle.count else { return nil }
    for index in start...(bytes.count - needle.count)
    where bytes[index..<(index + needle.count)].elementsEqual(needle) {
      return index
    }
    return nil
  }
}

/// A key press, a paste or a mouse event, read from the terminal.
public enum Key: Equatable, Sendable {
  case character(Character)
  /// Text pasted in one go; terminals mark it with bracketed paste.
  case paste(String)
  case enter
  case escape
  case backspace
  case delete
  case tab
  case backTab
  case up
  case down
  case left
  case right
  /// Option-left and option-right: one word at a time.
  case wordLeft
  case wordRight
  /// Option-backspace: the word before the caret.
  case deleteWord
  case home
  case end
  case pageUp
  case pageDown
  /// Control plus a letter, such as control("c").
  case control(Character)
  /// Option (or Alt) plus a character the screen has no use for.
  case alt(Character)
  case mouse(Mouse)
}

/// A mouse event at a cell, counted from 0 at the top left.
public struct Mouse: Equatable, Sendable {
  public enum Action: Equatable, Sendable {
    case press
    case release
    /// The pointer moved, with or without a button held.
    case move
    case wheelUp
    case wheelDown
  }

  public let action: Action
  /// 0 is the main button.
  public let button: Int
  public let column: Int
  public let row: Int

  public init(_ action: Action, button: Int = 0, column: Int, row: Int) {
    self.action = action
    self.button = button
    self.column = column
    self.row = row
  }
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
        // A terminal's report, ESC ] digits … ended by BEL or ESC \, such as a colour answer
        // that came late: never a key.
        if next == UInt8(ascii: "]"), index + 2 < bytes.count,
          (UInt8(ascii: "0")...UInt8(ascii: "9")).contains(bytes[index + 2])
        {
          var end = index + 2
          while end < bytes.count, bytes[end] != 0x07,
            !(bytes[end] == 0x1B && end + 1 < bytes.count && bytes[end + 1] == UInt8(ascii: "\\"))
          {
            end += 1
          }
          if end < bytes.count {
            index = end + (bytes[end] == 0x07 ? 1 : 2)
          } else {
            // The rest comes in the next read; a report longer than this is noise.
            if bytes.count - index < 256 { pending = Array(bytes[index...]) }
            index = bytes.count
          }
          continue
        }
        guard next == UInt8(ascii: "[") || next == UInt8(ascii: "O") else {
          // Option combinations arrive as escape and the key, in one read.
          switch next {
          case UInt8(ascii: "b"): keys.append(.wordLeft)
          case UInt8(ascii: "f"): keys.append(.wordRight)
          case 0x7F, 0x08: keys.append(.deleteWord)
          case 0x20...0x7E: keys.append(.alt(Character(Unicode.Scalar(next))))
          default:
            keys.append(.escape)
            index += 1
            continue
          }
          index += 2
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
        // 3 and 9 are option, 5 is control: both move by words.
        let byWord = [";3", ";5", ";9"].contains { parameter.hasSuffix($0) }
        switch (bytes[end], parameter) {
        case (UInt8(ascii: "A"), _): keys.append(.up)
        case (UInt8(ascii: "B"), _): keys.append(.down)
        case (UInt8(ascii: "C"), _): keys.append(byWord ? .wordRight : .right)
        case (UInt8(ascii: "D"), _): keys.append(byWord ? .wordLeft : .left)
        case (UInt8(ascii: "H"), _): keys.append(.home)
        case (UInt8(ascii: "F"), _): keys.append(.end)
        case (UInt8(ascii: "Z"), _): keys.append(.backTab)
        case (UInt8(ascii: "~"), "1"), (UInt8(ascii: "~"), "7"): keys.append(.home)
        case (UInt8(ascii: "~"), "4"), (UInt8(ascii: "~"), "8"): keys.append(.end)
        case (UInt8(ascii: "~"), "3"): keys.append(.delete)
        case (UInt8(ascii: "~"), "5"): keys.append(.pageUp)
        case (UInt8(ascii: "~"), "6"): keys.append(.pageDown)
        case (UInt8(ascii: "~"), "200"): pasted = []
        case (UInt8(ascii: "M"), let parameter) where parameter.hasPrefix("<"),
          (UInt8(ascii: "m"), let parameter) where parameter.hasPrefix("<"):
          if let mouse = Self.mouse(parameter, released: bytes[end] == UInt8(ascii: "m")) {
            keys.append(.mouse(mouse))
          }
        case (UInt8(ascii: "M"), ""):
          // The older mouse report: three raw bytes follow. Skip them.
          guard end + 3 < bytes.count else {
            pending = Array(bytes[index...])
            index = bytes.count
            continue
          }
          end += 3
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

  /// Reads an SGR mouse report, "<button;column;row", with 1-based cells.
  private static func mouse(_ parameter: String, released: Bool) -> Mouse? {
    let numbers = parameter.dropFirst().split(separator: ";").compactMap { Int($0) }
    guard numbers.count == 3, numbers[1] >= 1, numbers[2] >= 1 else { return nil }
    let code = numbers[0]
    let action: Mouse.Action =
      if code & 64 != 0 {
        code & 1 == 0 ? .wheelUp : .wheelDown
      } else if released {
        .release
      } else if code & 32 != 0 {
        .move
      } else {
        .press
      }
    let button = code & 64 != 0 ? 0 : code & 3
    return Mouse(action, button: button, column: numbers[1] - 1, row: numbers[2] - 1)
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

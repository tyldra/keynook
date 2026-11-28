/// The text of a one-line field and its caret, edited the way macOS text fields and shells
/// are: arrows and option-arrows move, control-A and control-E jump to the ends, control-U
/// and control-K clear before and after the caret, control-W and option-backspace delete
/// a word.
struct TextInput: Equatable {
  private(set) var characters: [Character]
  /// Where the next character goes, from 0 to characters.count.
  private(set) var caret: Int

  init(_ text: String = "") {
    characters = Array(text)
    caret = characters.count
  }

  var text: String { String(characters) }
  var isEmpty: Bool { characters.isEmpty }
  var count: Int { characters.count }

  mutating func insert(_ text: String) {
    characters.insert(contentsOf: text, at: caret)
    caret += text.count
  }

  mutating func clear() {
    characters = []
    caret = 0
  }

  /// Applies a key that edits text or moves the caret. Returns false for any other key.
  /// With moves off, as in a hidden value, the caret stays at the end.
  mutating func apply(_ key: Key, allowMoves: Bool = true) -> Bool {
    switch key {
    case .left, .control("b"):
      if allowMoves { caret = max(0, caret - 1) }
    case .right, .control("f"):
      if allowMoves { caret = min(count, caret + 1) }
    case .home, .control("a"):
      if allowMoves { caret = 0 }
    case .end, .control("e"):
      caret = count
    case .wordLeft:
      if allowMoves { caret = wordStart(before: caret) }
    case .wordRight:
      if allowMoves { caret = wordEnd(after: caret) }
    case .backspace:
      guard caret > 0 else { break }
      characters.remove(at: caret - 1)
      caret -= 1
    case .delete, .control("d"):
      if caret < count { characters.remove(at: caret) }
    case .control("u"):
      characters.removeSubrange(0..<caret)
      caret = 0
    case .control("k"):
      characters.removeSubrange(caret...)
    case .control("w"), .deleteWord:
      let start = wordStart(before: caret)
      characters.removeSubrange(start..<caret)
      caret = start
    default:
      return false
    }
    return true
  }

  /// The part of the text that fits in `room` cells with the caret in view, and the caret's
  /// column within it.
  func visible(in room: Int) -> (text: String, caret: Int) {
    guard count >= room, room > 1 else { return (text, caret) }
    let start = max(0, min(caret - room + 1, count - room + 1))
    let end = min(count, start + room)
    return (String(characters[start..<end]), caret - start)
  }

  /// Letters and digits make words; underscores split them, so option-left walks
  /// OPENAI_API_KEY one part at a time.
  private func isWord(_ index: Int) -> Bool {
    characters[index].isLetter || characters[index].isNumber
  }

  private func wordStart(before position: Int) -> Int {
    var index = position
    while index > 0, !isWord(index - 1) { index -= 1 }
    while index > 0, isWord(index - 1) { index -= 1 }
    return index
  }

  private func wordEnd(after position: Int) -> Int {
    var index = position
    while index < count, !isWord(index) { index += 1 }
    while index < count, isWord(index) { index += 1 }
    return index
  }
}

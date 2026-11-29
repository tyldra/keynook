/// A box with a rounded border and a title, holding lines with their clickable parts and a
/// caret. The keys and the detail beside them are each one; every dialog is one, drawn over
/// the dimmed screen.
struct Panel {
  var title: String
  /// The border's style: the accent for the keys, a hairline for the detail and dialogs, bad
  /// for delete and uninstall.
  var border: Style
  var titleStyle: Style = .strong
  /// Added to every cell, border included: `.raised` for a dialog.
  var surface: Style = []
  /// The width with the border.
  var width: Int
  /// Shown at the right end of the top border, such as the number of keys.
  var corner: Line?
  /// Shown at the right end of the bottom border, such as how far the list has scrolled.
  var footnote: Line?
  private(set) var lines: [Line] = []
  /// Lines held at the bottom of the box, under whatever the body leaves empty.
  private(set) var pinned: [Line] = []
  private var pinnedTargets: [Frame.Target] = []
  private var rules: Set<Int> = []
  /// Lines with the focus bar beside them, in the column after the left border.
  private var bars: Set<Int> = []
  private(set) var targets: [Frame.Target] = []
  private(set) var caret: Frame.Caret?

  init(title: String, border: Style = .line, width: Int) {
    self.title = title
    self.border = border
    self.width = max(12, width)
  }

  /// The columns inside the border and its padding.
  var inner: Int { width - 4 }

  var next: Int { lines.count }

  /// Adds a line; with `bar`, the focus bar sits beside it, as beside a focused field.
  mutating func add(_ line: Line, click: Click? = nil, bar: Bool = false) {
    if let click { mark(0..<inner, click) }
    if bar { bars.insert(next) }
    lines.append(line)
  }

  /// A line across the box, joined to the border.
  mutating func addRule() {
    rules.insert(next)
    lines.append(Line())
  }

  /// Adds a line at the bottom of the box, below the body, with clickable columns.
  mutating func pin(_ line: Line, marks: [(columns: Range<Int>, click: Click)] = []) {
    for mark in marks {
      pinnedTargets.append(
        Frame.Target(row: pinned.count, columns: mark.columns, click: mark.click))
    }
    pinned.append(line)
  }

  /// Marks columns of the line about to be added.
  mutating func mark(_ columns: Range<Int>, _ click: Click) {
    targets.append(Frame.Target(row: next, columns: columns, click: click))
  }

  mutating func caret(at column: Int, visible: Bool = true) {
    if !visible, caret?.isVisible == true { return }
    caret = Frame.Caret(row: next, column: column, isVisible: visible)
  }

  /// A text field: one flat tinted line across the box. A hidden value shows as dots and a
  /// count. The focused field has the focus bar beside it and the caret.
  mutating func addField(
    _ input: TextInput, isSecret: Bool, placeholder: String, isFocused: Bool, click: Click? = nil
  ) {
    let room = inner - 2
    var content = Line()
    var caretColumn = 0
    if input.isEmpty {
      content.add(fit(placeholder, room), .quiet)
    } else if isSecret {
      let count = "  \(input.count) characters"
      let dots = min(input.count, max(4, room - count.count - 1))
      content.add(String(repeating: "•", count: dots))
      content.add(count, .quiet)
      caretColumn = dots
    } else {
      let shown = input.visible(in: room)
      content.add(shown.text)
      caretColumn = shown.caret
    }
    var field = Line(" ", .input)
    for span in content.spans { field.add(span.text, span.style.union(.input)) }
    if field.width < inner { field.add(String(repeating: " ", count: inner - field.width), .input) }
    if isFocused { caret(at: 1 + caretColumn) }
    add(field, click: click, bar: isFocused)
  }

  /// Buttons at the right end of a line; the default one is drawn in reverse.
  mutating func addButtons(_ buttons: [(label: String, style: Style, click: Click)]) {
    let total = buttons.map { $0.label.count + 2 }.reduce(0, +) + 2 * (buttons.count - 1)
    var line = Line()
    line.pad(to: max(0, inner - total))
    for (index, button) in buttons.enumerated() {
      if index > 0 { line.add("  ") }
      let start = line.width
      line.add(" \(button.label) ", button.style)
      mark(start..<line.width, button.click)
    }
    lines.append(line)
  }

  /// The box's lines, clickable parts and caret, counted from its top left corner.
  func drawn(height: Int? = nil) -> (lines: [Line], targets: [Frame.Target], caret: Frame.Caret?) {
    var body = lines
    if let height {
      let room = max(0, height - 2 - pinned.count)
      body = Array(body.prefix(room))
      while body.count < room { body.append(Line()) }
    }
    let bodyCount = body.count
    body += pinned
    let allTargets =
      targets.filter { $0.row < bodyCount }
      + pinnedTargets.map {
        Frame.Target(row: $0.row + bodyCount, columns: $0.columns, click: $0.click)
      }
    var drawn: [Line] = []
    var top = Line("╭─ ", border)
    top.add(title, titleStyle)
    top.add(" ", border)
    let cornerWidth = corner.map { $0.width + 2 } ?? 0
    top.add(String(repeating: "─", count: max(0, width - top.width - 1 - cornerWidth - 1)), border)
    if let corner {
      top.add(" ", border)
      top.spans += corner.spans
      top.add(" ", border)
    }
    top.pad(to: width - 2)
    top.add("─╮", border)
    drawn.append(top.truncated(to: width))
    for (index, line) in body.enumerated() {
      if rules.contains(index) {
        drawn.append(Line("├" + String(repeating: "─", count: width - 2) + "┤", border))
        continue
      }
      var row = Line("│", border)
      row.add(bars.contains(index) ? "┃" : " ", bars.contains(index) ? .accent : [])
      var content = line.truncated(to: inner)
      content.pad(to: inner)
      row.spans += content.spans
      row.add(" │", border)
      drawn.append(row)
    }
    var bottom = Line("╰", border)
    let footWidth = footnote.map { $0.width + 2 } ?? 0
    bottom.add(String(repeating: "─", count: max(0, width - 2 - footWidth - 1)), border)
    if let footnote {
      bottom.add(" ", border)
      bottom.spans += footnote.spans
      bottom.add(" ", border)
    }
    bottom.pad(to: width - 2)
    bottom.add("─╯", border)
    drawn.append(bottom.truncated(to: width))
    if !surface.isEmpty {
      drawn = drawn.map { line in
        Line(spans: line.spans.map { Span(text: $0.text, style: $0.style.union(surface)) })
      }
    }
    let rows = drawn.count - 2
    return (
      drawn,
      allTargets.filter { $0.row < rows }.map {
        Frame.Target(
          row: $0.row + 1, columns: ($0.columns.lowerBound + 2)..<($0.columns.upperBound + 2),
          click: $0.click)
      },
      caret.flatMap {
        $0.row < rows
          ? Frame.Caret(row: $0.row + 1, column: $0.column + 2, isVisible: $0.isVisible) : nil
      }
    )
  }
}

extension Frame {
  /// Draws a box over the frame at a row and column, keeping what's around it.
  mutating func overlay(
    _ box: (lines: [Line], targets: [Frame.Target], caret: Frame.Caret?), top: Int, left: Int
  ) {
    for (index, line) in box.lines.enumerated() where top + index < lines.count {
      lines[top + index] = lines[top + index].overlaid(with: line, at: left)
    }
    targets += box.targets.map {
      Target(
        row: $0.row + top, columns: ($0.columns.lowerBound + left)..<($0.columns.upperBound + left),
        click: $0.click)
    }
    if let boxCaret = box.caret {
      if boxCaret.isVisible || caret?.isVisible != true {
        caret = Caret(
          row: boxCaret.row + top, column: boxCaret.column + left, isVisible: boxCaret.isVisible)
      }
    }
  }
}

extension Line {
  /// The cells from `range`, keeping their styles.
  func slice(_ range: Range<Int>) -> Line {
    var result = Line()
    var column = 0
    for span in spans {
      let end = column + span.text.count
      let low = max(range.lowerBound, column)
      let high = min(range.upperBound, end)
      if low < high {
        let text = Array(span.text)
        result.add(String(text[(low - column)..<(high - column)]), span.style)
      }
      column = end
    }
    return result
  }

  /// This line with `other` drawn over it from `column`.
  func overlaid(with other: Line, at column: Int) -> Line {
    var result = slice(0..<column)
    result.pad(to: column)
    result.spans += other.spans
    let end = column + other.width
    if width > end { result.spans += slice(end..<width).spans }
    return result
  }

  /// This line with `style` added to the cells in `range`.
  func adding(_ style: Style, in range: Range<Int>) -> Line {
    let end = max(width, range.upperBound)
    var padded = self
    padded.pad(to: end)
    var result = padded.slice(0..<range.lowerBound)
    for span in padded.slice(range).spans {
      result.add(span.text, span.style.union(style))
    }
    result.spans += padded.slice(range.upperBound..<end).spans
    return result
  }

  /// The line as it looks behind a dialog: faint and flat on a darker surface.
  var dimmed: Line {
    var result = Line()
    for span in spans { result.add(span.text, [.faint, .scrim]) }
    return result
  }
}

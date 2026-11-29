import Foundation
import KeynookCore

/// Drawing: a header line, the keys panel with the detail panel beside it on a wide screen, or
/// the settings page, the hints along the bottom, then any dialog over the dimmed screen and a
/// notice in the corner.
extension KeynookScreen {
  static func count(_ number: Int) -> String { number == 1 ? "1 key" : "\(number) keys" }

  /// Rows for keys in a window `height` lines tall: what the header, the hints, the panel's
  /// border, the search box, the gap under it and the column heads leave, and the status line
  /// under the keys when the detail panel is off.
  static func listHeight(for height: Int, withStatus: Bool) -> Int {
    let tall = isTall(height)
    return max(1, height - 6 - (tall ? 1 : 0) - (withStatus && tall ? 1 : 0))
  }

  /// A window tall enough for the gap under the search box and the status line; a shorter
  /// one gives them up to keep keys in view.
  static func isTall(_ height: Int) -> Bool { height >= 12 }

  /// The detail panel sits beside the keys in a window this wide or wider, unless values show.
  static let detailWidth = 96

  func showsDetail(width: Int) -> Bool {
    width >= Self.detailWidth && shownValues == nil && !rows.isEmpty && loadError == nil
  }

  /// Settings take the panels' place, and stay behind the dialogs they open.
  var showsSettingsPage: Bool {
    switch mode {
    case .settings, .uninstall: true
    case .exportFile(_, let fromUninstall): fromUninstall
    case .update(_, _, let fromSettings): fromSettings
    default: false
    }
  }

  /// The lines of a frame, for tests and callers that don't click.
  public func lines(width: Int, height: Int) -> [Line] {
    frame(width: width, height: height).lines
  }

  /// Exactly `height` lines, none wider than `width`, with the clickable parts marked.
  public func frame(width: Int, height: Int) -> Frame {
    var frame = Frame()
    let rows = max(height, 8)
    frame.lines = Array(repeating: Line(), count: rows)
    let header = headerLine(width: width)
    frame.overlay(Self.strip(header), top: 0, left: 0)
    if showsSettingsPage, let page = settingsPage(width: width, height: rows - 2) {
      frame.overlay(page.drawn(height: rows - 2), top: 1, left: 0)
    } else {
      let detail = showsDetail(width: width)
      let listWidth = detail ? width * 62 / 100 : width
      frame.overlay(
        listPanel(width: listWidth, height: rows - 2, withStatus: !detail).drawn(height: rows - 2),
        top: 1, left: 0)
      if detail, let panel = detailPanel(width: width - listWidth) {
        frame.overlay(panel.drawn(height: rows - 2), top: 1, left: listWidth)
      }
    }
    let hints = footer(width: width)
    frame.overlay(Self.strip(hints), top: rows - 1, left: 0)
    if isDialogOpen {
      // Behind a dialog everything fades but the hints, which still work.
      frame.lines = frame.lines.map(\.dimmed)
      frame.targets = []
      frame.caret = nil
      frame.lines[rows - 1] = Line()
      frame.overlay(Self.strip(hints), top: rows - 1, left: 0)
    }
    if let dialog = dialogPanel(width: width, height: rows) {
      let drawn = dialog.panel.drawn()
      let tall = drawn.lines.count
      let top = dialog.top ?? max(1, (rows - 1 - tall) / 2)
      let left = dialog.left ?? max(0, (width - dialog.panel.width) / 2)
      frame.targets.append(Frame.Target(row: -1, columns: 0..<0, click: .nothing))
      for row in 0..<tall {
        frame.targets.append(
          Frame.Target(
            row: top + row, columns: left..<(left + dialog.panel.width), click: .inside))
      }
      frame.overlay(drawn, top: top, left: left)
      // A shadow one row down and two columns right.
      for row in (top + 1)...(top + tall) where row < rows - 1 {
        let columns =
          row == top + tall
          ? (left + 2)..<(left + dialog.panel.width + 2)
          : (left + dialog.panel.width)..<(left + dialog.panel.width + 2)
        frame.lines[row] = frame.lines[row].adding(.shadow, in: columns)
      }
    }
    if let toast = toastLines(width: width) {
      let top = max(1, rows - 2 - toast.count)
      let left = max(0, width - (toast.first?.width ?? 0) - 2)
      frame.overlay((toast, [], nil), top: top, left: left)
    }
    frame.lines = Array(frame.lines.prefix(height)).map { $0.truncated(to: width) }
    frame.targets.removeAll { $0.row < 0 || $0.row >= height }
    showHover(in: &frame)
    if let caret = frame.caret {
      frame.caret =
        caret.row < height && caret.column < width ? caret : nil
    }
    return frame
  }

  /// One line with its clickable columns, as a box `overlay` takes.
  private static func strip(_ part: (line: Line, marks: [(columns: Range<Int>, click: Click)]))
    -> (lines: [Line], targets: [Frame.Target], caret: Frame.Caret?)
  {
    (
      [part.line], part.marks.map { Frame.Target(row: 0, columns: $0.columns, click: $0.click) },
      nil
    )
  }

  /// Marks what the pointer is over, if a click there does something, and picks the pointer's
  /// shape: a hand over things that act, a text cursor over the search box.
  private func showHover(in frame: inout Frame) {
    guard let pointer,
      let target = frame.targets.last(where: {
        $0.row == pointer.row && $0.columns.contains(pointer.column)
      })
    else { return }
    switch target.click {
    case .nothing, .inside: return
    case .row where isDialogOpen: return
    case .search:
      frame.pointer = .text
    default:
      frame.pointer = .pointer
    }
    // The selected row already stands out; it only takes the hand.
    if case .row(let index) = target.click, index == cursor { return }
    frame.lines[target.row] = frame.lines[target.row].adding(.hovered, in: target.columns)
  }

  // MARK: - Header and hints

  /// The app's name, the profile on, where it was chosen and the project; on the right, what
  /// to keep in mind (values on screen, a newer version) and the version. Prod tints the line.
  func headerLine(width: Int) -> (line: Line, marks: [(columns: Range<Int>, click: Click)]) {
    let prod = profileView.profile == .prod
    var line = Line(" ")
    var marks: [(columns: Range<Int>, click: Click)] = []
    line.add("keynook", .strong)
    if rows.isEmpty, loadError == nil {
      line.add("  API keys in your Keychain, by name", .quiet)
    } else {
      if let profile = profileView.profile {
        line.add("  ")
        let start = line.width
        line.add(
          " ◆ \(prod ? "PROD" : profile.name) ",
          prod ? [.bad, .focused, .strong] : [.chip, .accent, .strong])
        marks.append((start..<line.width, .key(.character("P"))))
        line.add(" " + profileView.sourceWords, prod ? .bad : .quiet)
      }
      if let project = profileView.project {
        line.add("  in ", .quiet)
        line.add(project)
      }
    }
    var right = Line()
    var rightMarks: [(columns: Range<Int>, click: Click)] = []
    if shownValues != nil {
      right.add(" values shown ", [.chip, .warn, .strong])
      right.add("  ")
    }
    if let newer = newerVersion {
      let start = right.width
      right.add(" ↑ \(newer) ", [.chip, .warn, .strong])
      rightMarks.append((start..<right.width, .key(.character("U"))))
      right.add("  ")
    }
    if let version { right.add("v\(version)", .quiet) }
    right.add(" ")
    let offset = max(line.width + 2, width - right.width)
    line.pad(to: offset)
    line.spans += right.spans
    marks += rightMarks.map {
      (($0.columns.lowerBound + offset)..<($0.columns.upperBound + offset), $0.click)
    }
    line.pad(to: width)
    if prod {
      line = Line(
        spans: line.spans.map {
          Span(
            text: $0.text, style: $0.style.contains(.focused) ? $0.style : $0.style.union(.prodBar))
        })
    }
    return (line, marks)
  }

  /// The keys that work now, with the hints people need least dropped first in a narrow
  /// window; in the list, commands, help and quit stay at the right end.
  func footer(width: Int) -> (line: Line, marks: [(columns: Range<Int>, click: Click)]) {
    typealias Hint = (key: String, action: String, press: Key?)
    var hints: [Hint]
    var pinned: [Hint] = []
    let close: Hint = ("esc", "close", .escape)
    let cancel: Hint = ("esc", "cancel", .escape)
    switch mode {
    case .browse:
      if rows.isEmpty, loadError == nil {
        hints = [
          ("↑ ↓", "choose", nil), ("⏎", "start", .enter), ("a", "add", .character("a")),
          ("i", "import", .character("i")), (",", "settings", .character(",")),
        ]
      } else {
        hints = [
          ("⏎", "copy", .enter), ("/", "search", .character("/")),
          ("space", "actions", .character(" ")),
          ("tab", shownValues == nil ? "show values" : "hide values", .tab),
          ("P", "profile", .character("P")), ("a", "add", .character("a")),
          ("e", "edit", .character("e")), ("s", "where", .character("s")),
          ("r", "rename", .character("r")), ("d", "delete", .character("d")),
          (",", "settings", .character(",")),
        ]
        if selectedItem?.base != nil { hints.append(("← →", "fold", nil)) }
        pinned = [("⌃K", "commands", .control("k"))]
      }
      pinned += [("?", "help", .character("?")), ("q", "quit", .character("q"))]
    case .search:
      hints = [("↑ ↓", "move", nil), ("⏎", "done", .enter), ("esc", "clear", .escape)]
    case .add(let form):
      switch form.focus {
      case .name, .value:
        hints = [
          ("⏎", "next", .enter), ("tab", "next field", .tab), ("⌃S", "add", .control("s")), cancel,
        ]
      case .scope, .profile:
        hints = [
          ("← →", "choose", nil), ("⏎", "next", .enter), ("⌃S", "add", .control("s")), cancel,
        ]
      case .cancel, .add:
        hints = [("← →", "move", nil), ("⏎", "press", .enter), cancel]
      }
    case .rename: hints = [("⏎", "rename", .enter), cancel]
    case .newValue: hints = [("⏎", "save", .enter), cancel]
    case .importFile: hints = [("tab", "complete", .tab), ("⏎", "import", .enter), cancel]
    case .scope:
      hints = [("↑ ↓", "choose", nil), ("1 2 3", "pick", nil), ("⏎", "save", .enter), cancel]
    case .delete:
      hints = [("← →", "choose", nil), ("y", "delete", .character("y")), ("esc", "keep", .escape)]
    case .settings(let state, let row):
      switch row {
      case .uninstall:
        hints = [
          ("↑ ↓", "move", nil), ("⏎", "uninstall…", .enter), ("esc", "back to keys", .escape),
        ]
      case .checkUpdates:
        hints = [
          ("↑ ↓", "move", nil), ("⏎", state.newerVersion == nil ? "check" : "update…", .enter),
          ("esc", "back to keys", .escape),
        ]
      default:
        hints = [("↑ ↓", "move", nil), ("← →", "change", nil), ("esc", "back to keys", .escape)]
      }
    case .setup(_, _, let focus):
      hints =
        focus == .terminals || focus == .apps
        ? [
          ("↑ ↓", "move", nil), ("space", "tick", .character(" ")),
          ("y", "set up", .character("y")),
        ]
        : [("← →", "move", nil), ("⏎", "press", .enter), ("esc", "not now", .escape)]
    case .uninstall:
      hints = [("← →", "move", nil), ("⏎", "press", .enter), ("esc", "keep", .escape)]
    case .update:
      hints = [("← →", "move", nil), ("⏎", "press", .enter), ("esc", "later", .escape)]
    case .actions, .palette:
      hints = [("↑ ↓", "move", nil), ("⏎", "choose", .enter), close]
    case .profile:
      hints = [("tab", "next", .tab), ("← →", "choose", nil), ("⏎", "switch", .enter), cancel]
    case .exportFile: hints = [("⏎", "export", .enter), cancel]
    case .checks, .help: hints = [close]
    }
    func measure(_ hints: [Hint]) -> Int {
      guard !hints.isEmpty else { return 0 }
      return hints.map { $0.key.count + 1 + $0.action.count }.reduce(0, +) + 3 * (hints.count - 1)
    }
    let pinnedWidth = pinned.isEmpty ? 0 : measure(pinned) + 4
    for dropped in [
      "fold", "rename", "edit", "add", "settings", "where", "delete", "profile", "actions",
      "show values", "hide values", "search", "next field",
    ]
    where 1 + measure(hints) + pinnedWidth > width {
      hints.removeAll { $0.action == dropped }
    }
    var line = Line(" ")
    var marks: [(columns: Range<Int>, click: Click)] = []
    func put(_ hints: [Hint]) {
      for (index, hint) in hints.enumerated() {
        if index > 0 { line.add("   ") }
        let start = line.width
        line.add(hint.key, .strong)
        line.add(" " + hint.action, .quiet)
        if let press = hint.press { marks.append((start..<line.width, .key(press))) }
      }
    }
    put(hints)
    if !pinned.isEmpty {
      line.pad(to: max(line.width + 4, width - measure(pinned) - 1))
      put(pinned)
    }
    return (line, marks)
  }

  // MARK: - Keys and detail

  /// The keys panel: the search box, then the keys, with NAME_DEV and NAME_PROD under NAME.
  private func listPanel(width: Int, height: Int, withStatus: Bool) -> Panel {
    var panel = Panel(title: "Keys", border: .accent, width: width)
    panel.titleStyle = [.accent, .strong]
    let items = visibleItems
    let inner = panel.inner
    let matched = items.compactMap(\.row).count
    panel.corner = Line(
      filter.isEmpty ? Self.count(rows.count) : "\(matched) of \(Self.count(rows.count))", .quiet)

    // The search box, right above the list it filters.
    var search = Line()
    if case .search = mode {
      search.add("/ ", .accent)
      let shown = filter.visible(in: inner - 20)
      search.add(shown.text)
      panel.caret(at: 2 + shown.caret)
    } else if !filter.isEmpty {
      search.add("/ ", .accent)
      search.add(filter.text)
      search.pad(to: inner - 17)
      search.add("esc clears", .quiet)
    } else {
      search.add("/ ", .quiet)
      search.add("Search keys", .quiet)
    }
    panel.add(search, click: .search)
    let tall = Self.isTall(height + 2)
    if tall { panel.add(Line()) }

    if let loadError {
      panel.add(Line("Couldn't read your keys.", .bad))
      panel.add(Line(loadError, .quiet))
      panel.add(Line())
      panel.add(Line("Press c to run the checks.", .quiet))
      return panel
    }
    if rows.isEmpty {
      addStarter(to: &panel)
      return panel
    }
    let showValue = inner >= 44
    let goesWidth = 17
    let longestValue = shownValues?.values.map(\.exposed.count).max() ?? 0
    let valueWidth =
      !showValue ? 0 : shownValues == nil ? 11 : max(14, min(longestValue + 2, (inner - 22) / 2))
    let longest = items.map(\.name.rawValue.count).max() ?? 0
    let nameWidth = max(8, min(longest + 1, inner - 2 - valueWidth - goesWidth - 1))
    let valueColumn = 2 + nameWidth + 1
    let goesColumn = valueColumn + valueWidth
    var header = Line("  ")
    header.add("Name", .quiet)
    header.pad(to: valueColumn)
    if showValue {
      header.add("Value", .quiet)
      header.pad(to: goesColumn)
    }
    header.add("Goes to", .quiet)
    panel.add(header)

    if items.isEmpty {
      panel.add(Line())
      panel.add(Line("  Nothing matches “\(filter.text)”.", .quiet))
      return panel
    }
    let room = Self.listHeight(for: height + 2, withStatus: withStatus)
    for (index, item) in items.enumerated().dropFirst(scroll).prefix(room) {
      let isSelected = index == cursor
      var line = Line()
      line.add(isSelected && drawsSurfaces ? "▎" : " ", .accent)
      var nameSpans = 0..<0
      switch item {
      case .key(let row, let hasProfiles):
        line.add(hasProfiles ? (folded.contains(row.name) ? "▸" : "▾") : " ", .quiet)
        let start = line.spans.count
        line.spans += highlighted(fit(row.name.rawValue, nameWidth - 1)).spans
        nameSpans = start..<line.spans.count
      case .group(let name):
        line.add(folded.contains(name) ? "▸" : "▾", .quiet)
        let start = line.spans.count
        line.spans += highlighted(fit(name.rawValue, nameWidth - 1)).spans
        nameSpans = start..<line.spans.count
      case .variant(_, let profile, let last):
        line.add(" ")
        line.add(last ? "└─ " : "├─ ", .line)
        line.add(
          " \(profile.name) ", profile == .prod ? [.chip, .warn, .strong] : [.chip, .strong])
        line.add(" " + profile.suffix, .quiet)
      }
      line.pad(to: valueColumn)
      if showValue {
        if case .group = item {
          let count = rows.filter { row in
            groupingProfiles.contains { $0.base(of: row.name) == item.name }
          }.count
          line.add("\(count) profiles", .quiet)
        } else if let row = item.row {
          if let value = shownValues?[row.name] {
            line.add(fit(Self.printable(value.exposed), valueWidth - 2), .strong)
          } else if row.length != nil {
            // Dots for the hidden part, then the last four characters of a long value.
            line.add("••••", .line)
            if let ending = row.ending { line.add(String(ending.dropFirst()), .quiet) }
          } else {
            line.add("—", .quiet)
          }
        }
        line.pad(to: goesColumn)
      }
      if case .variant(let row, let profile, _) = item {
        if let base = item.base, profileInUse(for: base) == profile {
          line.add("◆ in use", .accent)
        } else {
          let status = row.status
          line.add(status.symbol, status.symbolStyle)
          line.add(" " + status.text, status.style)
        }
      } else if let row = item.row {
        let status = row.status
        line.add(status.symbol, status.symbolStyle)
        line.add(" " + status.text, status.style)
      }
      if isSelected {
        line.pad(to: inner)
        if drawsSurfaces {
          // A soft surface across the row, a marker in the accent at its edge and the name
          // in bold.
          line = Line(
            spans: line.spans.enumerated().map { offset, span in
              var style = span.style.union(.selected)
              if nameSpans.contains(offset) { style.insert(.strong) }
              return Span(text: span.text, style: style)
            })
        } else {
          // A bar across the whole row in reverse, which reads as a bar with no colour at all.
          line = Line(
            spans: line.spans.map {
              Span(text: $0.text, style: $0.style.intersection(.field).union(.selected))
            })
        }
        panel.caret(at: 0, visible: false)
      }
      panel.add(line, click: .row(index))
    }
    if items.count > room {
      let last = min(scroll + room, items.count)
      panel.footnote = Line("\(scroll + 1)–\(last) of \(items.count)", .quiet)
    }
    if withStatus, tall { panel.pin(statusLine()) }
    return panel
  }

  /// With no keys, the list says so and offers the ways to bring them in.
  private func addStarter(to panel: inout Panel) {
    panel.add(Line("  No keys yet", .strong))
    panel.add(Line())
    for piece in wrap(
      "Keynook keeps your API keys in the Keychain and gives them to your terminals and apps by name. Bring them in:",
      min(panel.inner - 4, 72))
    {
      panel.add(Line("  " + piece, .quiet))
    }
    for (index, part) in starterParts.enumerated() {
      panel.add(Line())
      let isSelected = index == cursor
      let surface: Style = isSelected && drawsSurfaces ? .selected : []
      var title = Line()
      title.add(isSelected ? (drawsSurfaces ? "▎ " : "› ") : "  ", .accent)
      title.add(part.title, [.strong])
      let key =
        switch part {
        case .importFound: index == cursor ? "⏎" : ""
        case .addKey: "a"
        case .importFile: "i"
        }
      title.pad(to: min(panel.inner, 76) - key.count)
      title.add(key, .quiet)
      var meaning = Line("  ")
      meaning.add(fit(part.meaning, min(panel.inner, 76) - 2), .quiet)
      meaning.pad(to: min(panel.inner, 76))
      panel.add(title.styled(surface), click: .part(index))
      panel.add(meaning.styled(surface), click: .part(index))
    }
  }

  /// A value with control characters made harmless: one would reach the terminal as a command.
  static func printable(_ value: String) -> String {
    String(
      String.UnicodeScalarView(
        value.unicodeScalars.map { $0.properties.generalCategory == .control ? "?" : $0 }))
  }

  /// A key's name with the part that matches the search underlined.
  private func highlighted(_ name: String) -> Line {
    let text = filter.text
    guard !text.isEmpty, let range = name.range(of: text, options: .caseInsensitive) else {
      return Line(name)
    }
    var line = Line(String(name[..<range.lowerBound]))
    line.add(String(name[range]), [.field, .strong, .accent])
    line.add(String(name[range.upperBound...]))
    return line
  }

  /// Under the keys when the detail panel is off: one sentence about the selected key.
  private func statusLine() -> Line {
    var line = Line("  ")
    if !isDialogOpen, loadError == nil {
      if let row = selected {
        line.add(row.explanation, .quiet)
      } else if let base = selectedItem?.base {
        line.add(fillSentence(for: base), .quiet)
      }
    }
    return line
  }

  /// What fills `base` here, in a sentence.
  private func fillSentence(for base: KeyName) -> String {
    let own = rows.contains { $0.name == base }
    guard let profile = profileView.profile else {
      return own
        ? "No profile is on here, so \(base) gets the key itself."
        : "No profile is on here, so no key fills \(base)."
    }
    if profileInUse(for: base) == profile {
      let place =
        switch profileView.source {
        case .terminal: "in this terminal"
        case .folder: "in this folder"
        case .everywhere: "everywhere, apps included"
        case .fileDefault, nil: "here"
        }
      return "\(base) gets the \(profile) value \(place)."
    }
    return own
      ? "No \(profile) value, so \(base) gets the key itself."
      : "No \(profile) value, so no key fills \(base) here."
  }

  /// Beside the keys on a wide screen: everything about the selected one.
  private func detailPanel(width: Int) -> Panel? {
    guard let item = selectedItem else { return nil }
    var panel = Panel(title: item.name.rawValue, width: width)
    let inner = panel.inner
    func label(_ text: String) { panel.add(Line(text, [.quiet, .strong])) }
    func paragraph(_ text: String, _ style: Style = .quiet) {
      for piece in wrap(text, inner) { panel.add(Line(piece, style)) }
    }
    switch item {
    case .key(let row, let hasProfiles):
      panel.add(
        Line(
          hasProfiles ? "\(row.scope.label) · its profiles below" : row.scope.label, .quiet))
    case .group(let name):
      let count = rows.filter { row in groupingProfiles.contains { $0.base(of: row.name) == name } }
        .count
      panel.add(Line("\(count) profile keys, no key of its own", .quiet))
    case .variant(_, let profile, _):
      panel.add(Line(fit("the \(profile) value of \(item.base?.rawValue ?? "")", inner), .quiet))
    }
    panel.add(Line())
    if let row = item.row {
      label("Value")
      if let length = row.length {
        var value = Line(String(repeating: "•", count: 8))
        if let ending = row.ending { value.add(String(ending.dropFirst())) }
        value.add("  \(length) characters", .quiet)
        panel.add(value)
      } else {
        panel.add(Line("No value in the Keychain.", .bad))
      }
      panel.add(Line())
      label("Goes to")
      var scope = Line()
      scope.add(row.scope.symbol, row.scope == .everywhere ? .accent : .quiet)
      scope.add(" " + row.scope.label)
      panel.add(scope)
      paragraph(row.scope.meaning(for: row.name.rawValue).capitalizedFirst + ".")
      if row.isProblem {
        panel.add(Line())
        paragraph("! " + row.explanation, .warn)
      }
      panel.add(Line())
    }
    if let base = item.base {
      label("Profiles")
      let inUse = profileInUse(for: base)
      for profile in groupingProfiles {
        guard let variant = profile.variant(of: base),
          let row = rows.first(where: { $0.name == variant })
        else { continue }
        var line = Line()
        line.add(inUse == profile ? "◆ " : "  ", .accent)
        line.add(
          " \(profile.name) ", profile == .prod ? [.chip, .warn, .strong] : [.chip, .strong])
        line.add(" " + profile.suffix, .quiet)
        if let ending = row.ending {
          line.pad(to: inner - 8)
          line.add("••••" + ending.dropFirst(), .quiet)
        }
        panel.add(line)
      }
      if let own = rows.first(where: { $0.name == base }) {
        var line = Line()
        line.add(inUse == nil && profileView.profile != nil ? "◆ " : "  ", .accent)
        line.add(" none ", [.chip, .strong])
        line.add(" the key itself", .quiet)
        if let ending = own.ending {
          line.pad(to: inner - 8)
          line.add("••••" + ending.dropFirst(), .quiet)
        }
        panel.add(line)
      }
      panel.add(Line())
      paragraph(fillSentence(for: base), [])
      panel.add(Line())
    }
    let name = item.base ?? item.name
    if let project = profileView.project,
      profileView.uses.contains(name) || profileView.uses.contains(item.name)
    {
      label("Used by")
      var line = Line(project)
      line.add("  .keynook", .quiet)
      panel.add(line)
    }
    return panel
  }

  /// A notice in the bottom right corner, over the panels: done, a problem, or news.
  private func toastLines(width: Int) -> [Line]? {
    guard let notice, notice.until > services.now() else { return nil }
    let (symbol, tone): (String, Style) =
      switch notice.tone {
      case .done: ("✓", .good)
      case .problem: ("×", .bad)
      case .info: ("↑", .accent)
      }
    let boxWidth = min(width - 4, max(30, notice.text.count + 8))
    let pieces = wrap(notice.text, boxWidth - 6)
    var lines: [Line] = []
    func row(_ symbol: String, _ text: String) -> Line {
      var line = Line("▌", tone)
      line.add(" ")
      line.add(symbol, tone.union(.strong))
      line.add(" ")
      line.add(text, symbol.isEmpty || symbol == " " ? .quiet : [])
      line.pad(to: boxWidth)
      return line.styled(.raised)
    }
    lines.append(row(" ", ""))
    for (index, piece) in pieces.enumerated() {
      lines.append(row(index == 0 ? symbol : " ", piece))
    }
    lines.append(row(" ", ""))
    return lines
  }

  // MARK: - Settings

  /// Settings in sections, one line a setting with its choices beside its name and the focused
  /// one explained beside it, or under it in a narrow window. The rows behind a dialog that
  /// settings opened show as they were.
  private func settingsPage(width: Int, height: Int) -> Panel? {
    let state: SettingsState
    let focused: SettingsRow
    switch mode {
    case .settings(let current, let row): (state, focused) = (current, row)
    default:
      guard let loaded = services.settings?.load() else { return nil }
      if case .update = mode {
        (state, focused) = (loaded, .checkUpdates)
      } else {
        (state, focused) = (loaded, .uninstall)
      }
    }
    var panel = Panel(title: "Settings", border: .accent, width: width)
    panel.titleStyle = [.accent, .strong]
    let inner = panel.inner
    let roomy = height >= 28
    let column = 25
    let whyColumn = column + 35
    let inline = inner >= whyColumn + 28
    let sections: [(String, [SettingsRow])] = [
      ("Where keys go", [.terminals, .openAtLogin]), ("Profiles", [.profile]),
      ("Clipboard", [.clipboard]), ("Look", [.accent]),
      ("Updates", [.automaticUpdates, .checkUpdates]),
    ]
    // The focused setting's explanation runs down beside the rows from its own; in a narrow
    // window it goes under the row instead.
    var beside: [String] = []
    func add(_ line: Line) {
      var line = line
      if inline, !beside.isEmpty {
        line.pad(to: whyColumn)
        line.add(beside.removeFirst(), .quiet)
      }
      panel.add(line)
    }
    for (number, section) in sections.enumerated() {
      if number > 0, roomy { add(Line()) }
      add(Line(section.0, [.quiet, .strong]))
      for row in section.1 {
        let isFocused = row == focused
        var line = Line()
        line.add(isFocused ? "▎ " : "  ", .accent)
        line.add(row == .checkUpdates ? "Version" : row.title, isFocused ? [.accent, .strong] : [])
        line.pad(to: column)
        panel.mark(0..<column, .part(row.rawValue))
        if row == .checkUpdates {
          line.add(state.version, .strong)
          if let newer = state.newerVersion {
            line.add("  \(newer) is out", .accent)
          } else {
            line.add("  up to date", .quiet)
          }
          line.add("   ")
          let start = line.width
          line.add(
            state.newerVersion.map { "  Update to \($0)…  " } ?? "  Check for updates  ",
            isFocused ? [.accent, .focused, .strong] : [.chip, .accent, .strong])
          panel.mark(start..<line.width, .part(row.rawValue))
        } else {
          let chosen = row.choice(in: state)
          for (index, choice) in row.choices.enumerated() {
            let start = line.width
            // The colour choices show their own colour.
            if row == .accent {
              line.add(
                " ■", Style.swatch(Accent.allCases[index]).union(index == chosen ? .chip : []))
            }
            line.add(
              segment(choice, chosen: index == chosen, focused: isFocused).text,
              segment(choice, chosen: index == chosen, focused: isFocused).style)
            panel.mark(start..<line.width, .option(row.rawValue * 10 + index))
            line.add(" ")
          }
        }
        let why =
          isFocused ? wrap(row.meaning(in: state), inline ? inner - whyColumn : inner - 4) : []
        if inline {
          if isFocused { beside = why }
          add(line)
        } else {
          panel.add(line)
          for piece in why { panel.add(Line("    " + piece, .quiet)) }
        }
      }
    }
    add(Line())
    let shells =
      switch (state.terminals, state.shellReady) {
      case (_, true): "This terminal gets your keys."
      case (true, false): "Open a new terminal to get your keys there."
      case (false, false): "Not connected: turn Terminals on above."
      }
    var shellLine = Line("Shells", [.quiet, .strong])
    shellLine.pad(to: column)
    shellLine.add(state.shellReady ? "✓ " : "○ ", state.shellReady ? .good : .quiet)
    shellLine.add(shells, state.shellReady ? [] : .quiet)
    add(shellLine)
    add(Line())
    var uninstall = Line("  ")
    let start = uninstall.width
    uninstall.add(
      "  \(SettingsRow.uninstall.title)  ",
      focused == .uninstall ? [.bad, .focused, .strong] : [.chip, .bad, .strong])
    panel.mark(start..<uninstall.width, .part(SettingsRow.uninstall.rawValue))
    panel.add(uninstall)
    if focused == .uninstall {
      for piece in wrap(SettingsRow.uninstall.meaning(in: state), inner - 4) {
        panel.add(Line("    " + piece, .quiet))
      }
    }
    return panel
  }

  /// One choice of a row of choices: tinted, and the chosen one in the accent; without
  /// colours, the chosen one sits in brackets.
  func segment(_ text: String, chosen: Bool, focused: Bool) -> (text: String, style: Style) {
    guard drawsSurfaces else {
      return (chosen ? "[\(text)]" : " \(text) ", chosen ? [.accent, .strong] : [])
    }
    guard chosen else { return (" \(text) ", [.chip, .quiet]) }
    return (" \(text) ", focused ? [.accent, .focused, .strong] : [.chip, .accent, .strong])
  }

  /// A row of choices, each clickable as `.option(base + index)`.
  private func segments(
    _ choices: [String], chosen: Int, focused: Bool, base: Int, into panel: inout Panel,
    bar: Bool
  ) {
    var line = Line()
    for (index, choice) in choices.enumerated() {
      if index > 0 { line.add(" ") }
      let start = line.width
      let shown = segment(choice, chosen: index == chosen, focused: focused)
      line.add(shown.text, shown.style)
      panel.mark(start..<line.width, .option(base + index))
    }
    panel.add(line, bar: bar)
  }

  // MARK: - Dialogs

  /// The open dialog, and where it goes when not in the middle. In a short window the add
  /// dialog drops its spacing so its buttons stay on screen.
  private func dialogPanel(width: Int, height: Int) -> (panel: Panel, top: Int?, left: Int?)? {
    let dialogWidth = min(width - 4, 66)
    let roomy = height >= 28
    func dialog(_ title: String, danger: Bool = false, width: Int? = nil) -> Panel {
      var panel = Panel(title: title, border: danger ? .bad : .line, width: width ?? dialogWidth)
      panel.titleStyle = danger ? [.bad, .strong] : .strong
      panel.surface = .raised
      panel.corner = Line("esc", .quiet)
      return panel
    }
    func secondary(_ focused: Bool) -> Style { focused ? [.focused, .strong] : [.chip] }
    func primary(_ focused: Bool) -> Style {
      focused ? [.accent, .focused, .strong] : [.chip, .accent, .strong]
    }
    func danger(_ focused: Bool) -> Style {
      focused ? [.bad, .focused, .strong] : [.chip, .bad, .strong]
    }
    switch mode {
    case .browse, .search, .settings:
      return nil
    case .add(let form):
      var panel = dialog("Add a key")
      if roomy { panel.add(Line()) }
      let onName = form.focus == .name
      panel.add(Line("Name", onName ? [.accent, .strong] : .strong), click: .part(0), bar: onName)
      panel.addField(
        form.name.input, isSecret: false, placeholder: "OPENAI_API_KEY",
        isFocused: onName, click: .part(0))
      panel.add(
        hintLine(form.name.error, "Letters, digits and _. Typing gpt-key gives GPT_KEY."),
        bar: onName)
      if roomy { panel.add(Line()) }
      let onValue = form.focus == .value
      panel.add(
        Line("Value", onValue ? [.accent, .strong] : .strong), click: .part(1), bar: onValue)
      panel.addField(
        form.value.input, isSecret: true, placeholder: "Paste or type it",
        isFocused: onValue, click: .part(1))
      panel.add(
        hintLine(form.value.error, "Hidden as you type: only its length shows."), bar: onValue)
      if roomy { panel.add(Line()) }
      let onScope = form.focus == .scope
      panel.add(
        Line("Goes to", onScope ? [.accent, .strong] : .strong), click: .part(2), bar: onScope)
      segments(
        KeyScope.allCases.map { "\($0.symbol) \($0.label)" }, chosen: form.scope,
        focused: onScope, base: 0, into: &panel, bar: onScope)
      for piece in wrap(KeyScope.allCases[form.scope].meaning().capitalizedFirst + ".", panel.inner)
      {
        panel.add(Line(piece, .quiet), bar: onScope)
      }
      if roomy { panel.add(Line()) }
      let onProfile = form.focus == .profile
      panel.add(
        Line("Profile", onProfile ? [.accent, .strong] : .strong), click: .part(3), bar: onProfile)
      segments(
        ["none"] + profileView.choices.map(\.name), chosen: form.profile, focused: onProfile,
        base: 10, into: &panel, bar: onProfile)
      let typed = (try? KeyName(form.name.input.text))?.rawValue ?? "NAME"
      let saved =
        profile(in: form).map {
          "Saved as \(typed)\($0.suffix): fills \(typed) when \($0) is on."
        } ?? "Saved as \(typed)."
      panel.add(Line(fit(saved, panel.inner), .quiet), bar: onProfile)
      panel.add(Line())
      panel.addButtons([
        ("Cancel", secondary(form.focus == .cancel), .key(.escape)),
        ("Add key", primary(form.focus == .add), .key(.control("s"))),
      ])
      return (panel, nil, nil)
    case .rename(let name, let field):
      var panel = dialog("Rename")
      panel.add(Line())
      var label = Line("New name for ")
      label.add(name.rawValue, .strong)
      panel.add(label)
      panel.addField(field.input, isSecret: false, placeholder: "", isFocused: true)
      panel.add(hintLine(field.error, "Shells and apps get the key under its new name."))
      panel.add(Line())
      panel.addButtons([
        ("Cancel", secondary(false), .key(.escape)), ("Rename", primary(true), .key(.enter)),
      ])
      return (panel, nil, nil)
    case .newValue(let name, let field):
      var panel = dialog("New value")
      panel.add(Line())
      var label = Line("A new value for ")
      label.add(name.rawValue, .strong)
      panel.add(label)
      panel.addField(field.input, isSecret: true, placeholder: "Paste or type it", isFocused: true)
      panel.add(hintLine(field.error, "Hidden as you type: only its length shows."))
      panel.add(Line())
      panel.addButtons([
        ("Cancel", secondary(false), .key(.escape)), ("Save", primary(true), .key(.enter)),
      ])
      return (panel, nil, nil)
    case .importFile(let field):
      var panel = dialog("Import keys")
      panel.add(Line())
      panel.add(Line("A .env, .json or .csv file, or a shell startup file"))
      panel.addField(
        field.input, isSecret: false, placeholder: ".env, keys.json or ~/.zshrc", isFocused: true)
      panel.add(hintLine(field.error, "Keys already in Keynook keep their value."))
      let suggestions = services.importSuggestions(field.input.text).prefix(4)
      if !suggestions.isEmpty {
        panel.add(Line())
        for (index, suggestion) in suggestions.enumerated() {
          var line = Line("  ")
          line.add(fit(suggestion, panel.inner - 10), index == 0 ? .strong : .quiet)
          if index == 0 {
            line.pad(to: panel.inner - 3)
            line.add("tab", .quiet)
          }
          panel.add(line)
        }
      }
      panel.add(Line())
      panel.addButtons([
        ("Cancel", secondary(false), .key(.escape)), ("Import", primary(true), .key(.enter)),
      ])
      return (panel, nil, nil)
    case .scope(let name, let choice):
      var panel = dialog("Where it goes")
      panel.add(Line())
      var label = Line("Where should ")
      label.add(name.rawValue, .strong)
      label.add(" go?")
      panel.add(label)
      let current = rows.first { $0.name == name }?.scope
      for (index, scope) in KeyScope.allCases.enumerated() {
        panel.add(Line())
        let isChosen = index == choice
        let surface: Style = isChosen && drawsSurfaces ? .selected : []
        var option = Line()
        option.add(isChosen ? "● " : "○ ", isChosen ? .accent : .quiet)
        option.add(scope.label, isChosen ? [.accent, .strong] : .strong)
        if scope == current { option.add("  now", .quiet) }
        option.pad(to: panel.inner - 1)
        option.add("\(index + 1)", .quiet)
        panel.add(option.styled(surface), click: .option(index))
        for piece in wrap(scope.meaning(for: name.rawValue).capitalizedFirst + ".", panel.inner - 2)
        {
          var more = Line("  " + piece, .quiet)
          more.pad(to: panel.inner)
          panel.add(more.styled(surface), click: .option(index))
        }
      }
      panel.add(Line())
      panel.addButtons([
        ("Cancel", secondary(false), .key(.escape)), ("Save", primary(true), .key(.enter)),
      ])
      return (panel, nil, nil)
    case .delete(let name, let deleteFocused):
      var panel = dialog("Delete \(name.rawValue)?", danger: true)
      panel.add(Line())
      for piece in wrap(
        "It leaves the Keychain, new terminals and the apps you open next. This can't be undone.",
        panel.inner)
      {
        panel.add(Line(piece))
      }
      panel.add(Line())
      panel.addButtons([
        ("Keep it", secondary(!deleteFocused), .key(.escape)),
        ("Delete key", danger(deleteFocused), .key(.character("y"))),
      ])
      return (panel, nil, nil)
    case .checks(let checks):
      var panel = dialog("Checks", width: min(width - 8, 96))
      panel.add(Line())
      for line in checksBody(checks, width: panel.inner) { panel.add(line) }
      return (panel, nil, nil)
    case .setup(let terminals, let apps, let focus):
      var panel = dialog("Set up Keynook")
      panel.corner = nil
      panel.add(Line())
      for piece in wrap(
        "Keynook keeps your API keys in the Keychain and hands them to your terminals and apps. Choose where they go:",
        panel.inner)
      {
        panel.add(Line(piece))
      }
      let settingsState = services.settings?.load()
      let parts: [(SetupPart, Bool, String, String)] = [
        (
          .terminals, terminals, "Terminals",
          terminals
            ? "Adds one marked line to \(settingsState?.shellFile ?? "~/.zshrc"); new terminals get your keys, and changes reach new tabs at once."
            : apps
              ? "Leaves \(settingsState?.shellFile ?? "~/.zshrc") alone. Terminal apps you open after login still get keys that go everywhere, through Apps; after a change, reopen the terminal app. Keys for shells only need this."
              : "Leaves \(settingsState?.shellFile ?? "~/.zshrc") alone; terminals won't get your keys."
        ),
        (
          .apps, apps, "Apps",
          "At each login, gives your keys to the apps you open, like your editor."
        ),
      ]
      for (part, on, title, meaning) in parts {
        panel.add(Line())
        let isFocused = part == focus
        var line = Line()
        line.add(on ? "[x] " : "[ ] ", isFocused ? [.accent, .strong] : .strong)
        line.add(title, isFocused ? [.accent, .strong] : .strong)
        panel.add(line, click: .part(part.rawValue), bar: isFocused)
        for piece in wrap(meaning, panel.inner - 4) {
          panel.add(Line("    " + piece, .quiet), click: .part(part.rawValue), bar: isFocused)
        }
      }
      panel.add(Line())
      panel.add(Line("Change either one later in Settings (,).", .quiet))
      panel.add(Line())
      panel.addButtons([
        ("Not now", secondary(focus == .notNow), .part(SetupPart.notNow.rawValue)),
        ("Set up", primary(focus == .setUp), .key(.character("y"))),
      ])
      return (panel, nil, nil)
    case .uninstall(let focus):
      var panel = dialog("Uninstall Keynook?", danger: true)
      panel.add(Line())
      let count = services.settings?.load().keyCount ?? rows.count
      let keys = count == 1 ? "your key" : "your \(count) keys"
      panel.add(Line("This removes:"))
      for item in [
        "\(keys) in the Keychain, and the values it gave apps",
        "its line in your shell startup file", "the login item", "its settings and log",
        "the keynook program",
      ] {
        var line = Line("  – ", .bad)
        line.add(item)
        panel.add(line)
      }
      panel.add(Line())
      for piece in wrap(
        "Deleted keys can't be brought back. Export first saves them to a .env, .json or .csv file.",
        panel.inner)
      {
        panel.add(Line(piece, .quiet))
      }
      panel.add(Line())
      panel.addButtons([
        ("Keep Keynook", secondary(focus == .keep), .key(.escape)),
        ("Export first…", secondary(focus == .export), .part(UninstallPart.export.rawValue)),
        ("Uninstall", danger(focus == .uninstall), .key(.character("y"))),
      ])
      return (panel, nil, nil)
    case .update(let newer, let installFocused, _):
      var panel = dialog("Update available")
      panel.add(Line())
      var versions = Line()
      if let current = services.settings?.load().version {
        versions.add(" \(current) ", [.chip, .strong])
        versions.add(" → ", .quiet)
      }
      versions.add(" \(newer) ", [.chip, .accent, .strong])
      panel.add(versions)
      panel.add(Line())
      panel.add(
        Line(
          "Keynook \(newer) is out."
            + (services.settings?.load().version).map { " You have \($0)." }.orEmpty))
      for piece in wrap(
        "Update now closes this screen, installs it and opens Keynook again. Your keys and settings stay as they are.",
        panel.inner)
      {
        panel.add(Line(piece, .quiet))
      }
      panel.add(Line())
      var news = Line("What's new  ", .quiet)
      news.add("github.com/tyldra/keynook/releases", .accent)
      panel.add(news)
      panel.add(Line())
      panel.addButtons([
        ("Later", secondary(!installFocused), .key(.escape)),
        ("Update now", primary(installFocused), .key(.character("y"))),
      ])
      return (panel, nil, nil)
    case .actions(let name, let focus):
      var panel = dialog(name.rawValue, width: min(dialogWidth, 40))
      panel.corner = nil
      for (index, action) in KeyAction.allCases.enumerated() {
        if action == .delete { panel.addRule() }
        var line = Line()
        let isFocused = index == focus
        line.add(isFocused ? "› " : "  ", .accent)
        let title = action.title(valuesShown: shownValues != nil)
        let style: Style =
          action == .delete
          ? (isFocused ? [.bad, .strong] : .bad) : (isFocused ? [.accent, .strong] : [])
        line.add(title, style)
        line.pad(to: panel.inner - action.label.count)
        line.add(action.label, .quiet)
        panel.add(line.styled(isFocused && drawsSurfaces ? .selected : []), click: .part(index))
      }
      // Beside the row it's for: under it, or over it near the bottom.
      let rowTop = (Self.isTall(height) ? 5 : 4) + cursor - scroll
      let tall = panel.lines.count + 2
      let top = rowTop + 1 + tall <= height - 1 ? rowTop + 1 : max(1, rowTop - tall)
      let left = max(0, min(28, width - panel.width - 2))
      return (panel, top, left)
    case .palette(let field, let focus):
      var panel = dialog("Commands", width: min(width - 6, 72))
      let all = paletteCommands(matching: "")
      let found = paletteCommands(matching: field.input.text)
      var prompt = Line()
      prompt.add("❯ ", .accent)
      let shown = field.input.visible(in: panel.inner - 14)
      prompt.add(shown.text)
      if field.input.isEmpty { prompt.add("Type an action or a key's name", .quiet) }
      prompt.pad(to: panel.inner - 9)
      let counter = "\(found.count) / \(all.count)"
      prompt.pad(to: panel.inner - counter.count)
      prompt.add(counter, .quiet)
      panel.caret(at: 2 + shown.caret)
      panel.add(prompt)
      panel.addRule()
      if found.isEmpty { panel.add(Line("Nothing matches.", .quiet)) }
      let first = max(0, min(focus - 9, found.count - 10))
      for (index, command) in found.enumerated().dropFirst(first).prefix(10) {
        let isFocused = index == focus
        var line = Line()
        line.add(isFocused ? "› " : "  ", .accent)
        line.add(fit(command.title, panel.inner - 14), isFocused ? .strong : [])
        line.pad(to: panel.inner - command.label.count)
        line.add(command.label, .quiet)
        panel.add(line.styled(isFocused && drawsSurfaces ? .selected : []), click: .part(index))
      }
      return (panel, 2, nil)
    case .profile(let form):
      var panel = dialog("Profile")
      panel.add(Line())
      panel.add(
        Line(fit("Which key fills each name: NAME, or NAME_DEV for dev.", panel.inner), .quiet))
      panel.add(Line())
      let onPick = form.focus == .pick
      panel.add(Line("Profile", onPick ? [.accent, .strong] : .strong), bar: onPick)
      segments(
        ["none"] + profileView.choices.map(\.name), chosen: form.pick, focused: onPick, base: 0,
        into: &panel, bar: onPick)
      panel.add(Line())
      let onReach = form.focus == .reach
      let reaches = profileReaches
      panel.add(Line("Where", onReach ? [.accent, .strong] : .strong), bar: onReach)
      segments(
        reaches.map { $0 == .folder ? "this folder" : "everywhere" }, chosen: form.reach,
        focused: onReach, base: 10, into: &panel, bar: onReach)
      let reach = reaches.indices.contains(form.reach) ? reaches[form.reach] : .everywhere
      let meaning =
        reach == .folder
        ? "Every terminal in \(profileView.project ?? "this folder"), at its next command."
        : "Every terminal in any folder, and apps you open from now on. Reopen open apps to give them the values."
      for piece in wrap(meaning, panel.inner) { panel.add(Line(piece, .quiet), bar: onReach) }
      if profileView.source == .terminal, let profile = profileView.profile {
        panel.add(Line())
        for piece in wrap(
          "This terminal stays on \(profile), set with keynook profile --here.", panel.inner)
        {
          panel.add(Line(piece, .warn))
        }
      }
      let choices = profileView.choices
      let picked = choices.indices.contains(form.pick - 1) ? choices[form.pick - 1] : nil
      let changes = profileChanges(to: picked)
      panel.add(Line())
      panel.add(Line("Changes", [.quiet, .strong]))
      if changes.isEmpty {
        panel.add(Line("No name changes its key.", .quiet))
      }
      for change in changes.prefix(4) {
        var line = Line(fit(change.name.rawValue, panel.inner - 22))
        line.pad(to: panel.inner - 20)
        line.add(change.from, .quiet)
        line.add(" → ", .quiet)
        line.add(change.to, change.to == Profile.prod.suffix ? [.warn, .strong] : .strong)
        panel.add(line)
      }
      if changes.count > 4 { panel.add(Line("and \(changes.count - 4) more", .quiet)) }
      panel.add(Line())
      panel.addButtons([
        ("Cancel", secondary(form.focus == .cancel), .part(ProfileForm.Part.cancel.rawValue)),
        (
          picked.map { "Switch to \($0)" } ?? "Turn it off",
          primary(form.focus == .apply || form.focus == .pick || form.focus == .reach),
          .part(ProfileForm.Part.apply.rawValue)
        ),
      ])
      return (panel, nil, nil)
    case .exportFile(let field, _):
      var panel = dialog("Export keys")
      panel.add(Line())
      panel.add(Line("The file to write: .env, .json or .csv"))
      panel.addField(
        field.input, isSecret: false, placeholder: "~/Desktop/keys.env", isFocused: true)
      if let error = field.error {
        panel.add(hintLine(error, ""))
      } else {
        for piece in wrap(
          "! Values are written in plain text, readable only by you. Delete the file when you're done.",
          panel.inner)
        {
          panel.add(Line(piece, .warn))
        }
      }
      panel.add(Line())
      panel.addButtons([
        ("Cancel", secondary(false), .key(.escape)), ("Export", primary(true), .key(.enter)),
      ])
      return (panel, nil, nil)
    case .help:
      var panel = dialog("Keys and mouse", width: min(width - 6, 100))
      panel.add(Line())
      for line in helpBody(width: panel.inner) { panel.add(line) }
      return (panel, nil, nil)
    }
  }

  /// The names whose key changes when `profile` is on instead of the one on now: the name,
  /// and the suffix of the key that fills it before and after ("itself" for the name's own).
  func profileChanges(to profile: Profile?) -> [(name: KeyName, from: String, to: String)] {
    var bases: [KeyName] = []
    for item in listItems(rows, profiles: groupingProfiles, folded: [], matching: "") {
      if let base = item.base, !bases.contains(base) { bases.append(base) }
    }
    return bases.compactMap { base in
      let now = profileInUse(for: base)
      let next: Profile? = profile.flatMap { candidate in
        candidate.variant(of: base).flatMap { name in
          rows.contains { $0.name == name } ? candidate : nil
        }
      }
      guard now != next else { return nil }
      return (base, now?.suffix ?? "itself", next?.suffix ?? "itself")
    }
  }

  private func hintLine(_ error: String?, _ hint: String) -> Line {
    if let error { return Line("× " + error, .bad) }
    return Line(hint, .quiet)
  }

  private func checksBody(_ checks: [DoctorCheck], width: Int) -> [Line] {
    var lines: [Line] = []
    let titleWidth = checks.map(\.title.count).max() ?? 0
    for check in checks {
      var line = Line()
      switch check.level {
      case .ok: line.add("✓", .good)
      case .warning: line.add("!", .warn)
      case .failure: line.add("×", .bad)
      }
      line.add("  ")
      line.add(check.title.padding(toLength: titleWidth, withPad: " ", startingAt: 0), .strong)
      line.add("  ")
      let indent = 3 + titleWidth + 2
      let summary = wrap(check.summary, max(20, width - indent))
      line.add(summary[0], check.level == .ok ? .quiet : [])
      lines.append(line)
      for more in summary.dropFirst() {
        lines.append(
          Line(String(repeating: " ", count: indent) + more, check.level == .ok ? .quiet : []))
      }
      if let fix = check.fix {
        for piece in wrap("→ " + fix, max(20, width - indent)) {
          lines.append(Line(String(repeating: " ", count: indent) + piece, .warn))
        }
      }
    }
    return lines
  }

  /// Every key, in columns as wide as the dialog allows.
  private func helpBody(width: Int) -> [Line] {
    typealias Group = (title: String, keys: [(key: String, meaning: String)])
    let selected: Group = (
      "The selected key",
      [
        ("⏎", "copy; the clipboard clears itself"), ("e", "give it a new value"),
        ("s", "choose where it goes"), ("r", "rename it"), ("d", "delete it"),
        ("space", "every action; or right-click it"), ("← →", "fold its profiles"),
      ]
    )
    let everything: Group = (
      "Everywhere",
      [
        ("↑ ↓  j k", "move"), ("/", "search"), ("⌃K", "every command"),
        ("tab", "show or hide every value"), ("P", "switch the profile"), ("a", "add a key"),
        ("i", "import .env, .json or .csv"), ("x", "export to a file"),
        ("p", "publish to apps"), ("c", "run the checks"), (",", "settings"),
        ("esc", "go back"), ("q", "quit"),
      ]
    )
    let typing: Group = (
      "In a dialog",
      [
        ("tab  ⏎", "next part"), ("← →", "choose an option or a button"),
        ("⌃S", "add the key from any part"), ("⌥← ⌥→", "move by word"),
        ("⌃A  ⌃E", "go to the start or end"), ("⌃W  ⌥⌫", "delete a word"),
        ("⌃U", "delete to the start"),
      ]
    )
    let mouse: Group = (
      "Mouse",
      [
        ("click", "select, or press"), ("double-click", "copy"), ("right-click", "actions"),
        ("scroll", "move"),
      ]
    )
    func lines(_ groups: [Group], width: Int) -> [Line] {
      var lines: [Line] = []
      for group in groups {
        if !lines.isEmpty { lines.append(Line()) }
        lines.append(Line(group.title, [.quiet, .strong]))
        let keyWidth = (group.keys.map(\.key.count).max() ?? 0) + 2
        for (key, meaning) in group.keys {
          var line = Line()
          line.add(key, .strong)
          line.pad(to: keyWidth)
          line.add(fit(meaning, max(4, width - keyWidth)), .quiet)
          lines.append(line)
        }
      }
      return lines
    }
    var body: [Line]
    if width >= 76 {
      let half = (width - 4) / 2
      let left = lines([selected, typing], width: half)
      let right = lines([everything, mouse], width: half)
      body = (0..<max(left.count, right.count)).map { index in
        var line = Line()
        if index < left.count { line.spans += left[index].spans }
        line.pad(to: half + 4)
        if index < right.count { line.spans += right[index].spans }
        return line
      }
    } else {
      body = lines([selected, everything, typing, mouse], width: width)
    }
    body.append(Line())
    body.append(
      Line("Values never show unless you press tab. In a script, use keynook get NAME.", .quiet))
    return body
  }
}

extension String? {
  var orEmpty: String { self ?? "" }
}

extension Line {
  /// This line with `style` added to every cell.
  func styled(_ style: Style) -> Line {
    guard !style.isEmpty else { return self }
    return Line(spans: spans.map { Span(text: $0.text, style: $0.style.union(style)) })
  }
}

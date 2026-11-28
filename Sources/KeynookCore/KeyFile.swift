import Foundation

/// The files keys are imported from and exported to, told apart by their extension: .json and
/// .csv by name, anything else (.env, .env.local, ~/.zshrc) read as NAME=value lines.
public enum KeyFileFormat: String, CaseIterable, Sendable {
  case dotenv
  case json
  case csv

  public static func of(path: String) -> KeyFileFormat {
    switch (path as NSString).pathExtension.lowercased() {
    case "json": .json
    case "csv": .csv
    default: .dotenv
    }
  }

  /// The file's keys as lines Keynook's import reads, numbered by line (.env), entry (.json)
  /// or row (.csv). Nothing that isn't text becomes a value.
  public func parse(_ text: String) -> [Dotenv.Line] {
    switch self {
    case .dotenv: Dotenv.parse(text)
    case .json: Self.parseJSON(text)
    case .csv: Self.parseCSV(text)
    }
  }

  public func render(_ entries: [(name: KeyName, value: SecretValue)]) -> String {
    switch self {
    case .dotenv: EnvFormat.dotenv.render(entries)
    case .json: EnvFormat.json.render(entries)
    case .csv:
      "name,value\n"
        + entries.map { "\(Self.csvField($0.name.rawValue)),\(Self.csvField($0.value.exposed))\n" }
        .joined()
    }
  }

  // MARK: - JSON

  /// `{"NAME": "value"}`, which keynook env --format json and most tools write; or a list of
  /// `{"name": …, "value": …}` objects (`key` for `name` works too), alone or under `"keys"`.
  static func parseJSON(_ text: String) -> [Dotenv.Line] {
    guard let object = try? JSONSerialization.jsonObject(with: Data(text.utf8)) else {
      return [Dotenv.Line(number: 1, name: nil, content: .unreadable("not valid JSON"))]
    }
    var list = object as? [Any]
    if let wrapped = (object as? [String: Any])?["keys"] as? [Any] { list = wrapped }
    if let list {
      return list.enumerated().map { index, item in
        let entry = item as? [String: Any] ?? [:]
        let name = (entry["name"] ?? entry["key"] ?? entry["NAME"] ?? entry["KEY"]) as? String
        guard let value = (entry["value"] ?? entry["VALUE"]) as? String else {
          return Dotenv.Line(number: index + 1, name: name, content: .unreadable("no text value"))
        }
        return Dotenv.Line(number: index + 1, name: name, content: .value(value))
      }
    }
    guard let map = object as? [String: Any] else {
      return [Dotenv.Line(number: 1, name: nil, content: .unreadable("not an object or a list"))]
    }
    return map.keys.sorted().enumerated().map { index, name in
      guard let value = map[name] as? String else {
        return Dotenv.Line(number: index + 1, name: name, content: .unreadable("not text"))
      }
      return Dotenv.Line(number: index + 1, name: name, content: .value(value))
    }
  }

  // MARK: - CSV

  /// Rows of name and value. A first row naming its columns (name, key or variable; value or
  /// secret) is a header and picks the columns; otherwise the first two columns are used.
  static func parseCSV(_ text: String) -> [Dotenv.Line] {
    let rows = csvRows(text)
    guard let first = rows.first else { return [] }
    let header = first.map { $0.trimmingCharacters(in: .whitespaces).lowercased() }
    let nameColumn = header.firstIndex { ["name", "key", "variable", "env"].contains($0) }
    let valueColumn = header.firstIndex { ["value", "secret", "password"].contains($0) }
    let hasHeader = nameColumn != nil && valueColumn != nil
    let (nameAt, valueAt) = (nameColumn ?? 0, valueColumn ?? 1)
    var lines: [Dotenv.Line] = []
    for (index, row) in rows.enumerated() where !(hasHeader && index == 0) {
      if row.allSatisfy({ $0.isEmpty }) { continue }
      let name =
        row.indices.contains(nameAt) ? row[nameAt].trimmingCharacters(in: .whitespaces) : nil
      guard row.indices.contains(valueAt) else {
        lines.append(
          Dotenv.Line(number: index + 1, name: name, content: .unreadable("no value column")))
        continue
      }
      lines.append(Dotenv.Line(number: index + 1, name: name, content: .value(row[valueAt])))
    }
    return lines
  }

  /// RFC 4180 rows: commas between fields, double quotes around a field that holds commas,
  /// quotes or line breaks, and "" for a quote inside one.
  static func csvRows(_ text: String) -> [[String]] {
    var rows: [[String]] = []
    var row: [String] = []
    var field = ""
    var quoted = false
    var characters = Array(text)
    if characters.first == "\u{FEFF}" { characters.removeFirst() }
    var index = 0
    while index < characters.count {
      let character = characters[index]
      if quoted {
        if character == "\"" {
          if index + 1 < characters.count, characters[index + 1] == "\"" {
            field.append("\"")
            index += 1
          } else {
            quoted = false
          }
        } else {
          field.append(character)
        }
      } else {
        switch character {
        case "\"": quoted = true
        case ",":
          row.append(field)
          field = ""
        case "\n", "\r\n", "\r":
          row.append(field)
          rows.append(row)
          row = []
          field = ""
        default: field.append(character)
        }
      }
      index += 1
    }
    if !field.isEmpty || !row.isEmpty {
      row.append(field)
      rows.append(row)
    }
    return rows
  }

  static func csvField(_ text: String) -> String {
    "\"" + text.replacingOccurrences(of: "\"", with: "\"\"") + "\""
  }
}

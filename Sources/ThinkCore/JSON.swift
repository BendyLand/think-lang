/// Minimal zero-dependency JSON parser and serializer for `--json` output and `--lsp`.
public struct JSONEntry: Equatable, Sendable {
    public var key: String
    public var value: JSONValue

    public init(_ key: String, _ value: JSONValue) {
        self.key = key
        self.value = value
    }
}

public indirect enum JSONValue: Equatable, Sendable {
    case null
    case bool(Bool)
    case number(Double)
    case int(Int64)
    case string(String)
    case array([JSONValue])
    case object([JSONEntry])

    public static func obj(_ entries: [(String, JSONValue)]) -> JSONValue {
        .object(entries.map { JSONEntry($0.0, $0.1) })
    }

    public subscript(key: String) -> JSONValue? {
        guard case .object(let entries) = self else { return nil }
        return entries.first(where: { $0.key == key })?.value
    }

    public var stringValue: String? {
        guard case .string(let s) = self else { return nil }
        return s
    }

    public var int64Value: Int64? {
        switch self {
        case .int(let n): n
        case .number(let f): Int64(f)
        default: nil
        }
    }

    public var intValue: Int? {
        guard let n = int64Value, n >= 0, let i = Int(exactly: n)
        else { return nil }
        return i
    }

    public var arrayValue: [JSONValue]? {
        guard case .array(let items) = self
        else { return nil }
        return items
    }

    public func toCompactString() -> String {
        var out = ""
        writeCompact(into: &out)
        return out
    }

    public func toPrettyString() -> String {
        var out = ""
        writePretty(into: &out, indent: 0)
        return out
    }

    private var isScalar: Bool {
        switch self {
        case .null, .bool, .int, .number, .string: true
        case .array, .object: false
        }
    }

    private func writeCompact(into out: inout String) {
        switch self {
        case .null:
            out += "null"
        case .bool(let b):
            out += b ? "true" : "false"
        case .int(let n):
            out += String(n)
        case .number(let f):
            if f.isFinite {
                out += String(f)
            }
            else {
                out += "null"
            }
        case .string(let s):
            Self.writeEscapedString(s, into: &out)
        case .array(let items):
            out.append("[")
            for (i, item) in items.enumerated() {
                if i > 0 { out.append(",") }
                item.writeCompact(into: &out)
            }
            out.append("]")
        case .object(let entries):
            out.append("{")
            for (i, entry) in entries.enumerated() {
                if i > 0 { out.append(",") }
                Self.writeEscapedString(entry.key, into: &out)
                out.append(":")
                entry.value.writeCompact(into: &out)
            }
            out.append("}")
        }
    }

    private func writePretty(into out: inout String, indent: Int) {
        let pad = String(repeating: "  ", count: indent)
        let nextPad = String(repeating: "  ", count: indent + 1)

        switch self {
        case .array(let items) where !items.isEmpty:
            if items.count <= 8 && items.allSatisfy(\.isScalar) {
                out.append("[")
                for (i, item) in items.enumerated() {
                    if i > 0 { out += ", " }
                    item.writeCompact(into: &out)
                }
                out.append("]")
            }
            else {
                out += "[\n"
                for (i, item) in items.enumerated() {
                    out += nextPad
                    item.writePretty(into: &out, indent: indent + 1)
                    if i + 1 < items.count { out.append(",") }
                    out.append("\n")
                }
                out += pad
                out.append("]")
            }

        case .object(let entries) where !entries.isEmpty:
            out += "{\n"
            for (i, entry) in entries.enumerated() {
                out += nextPad
                Self.writeEscapedString(entry.key, into: &out)
                out += ": "
                entry.value.writePretty(into: &out, indent: indent + 1)
                if i + 1 < entries.count { out.append(",") }
                out.append("\n")
            }
            out += pad
            out.append("}")

        default:
            writeCompact(into: &out)
        }
    }

    public static func writeEscapedString(_ s: String, into out: inout String) {
        out.append("\"")
        for sc in s.unicodeScalars {
            switch sc {
            case "\"": out += "\\\""
            case "\\": out += "\\\\"
            case "\n": out += "\\n"
            case "\r": out += "\\r"
            case "\t": out += "\\t"
            case "\u{08}": out += "\\b"
            case "\u{0C}": out += "\\f"
            case let c where c.value < 0x20:
                let hex = String(c.value, radix: 16)
                let padded = String(repeating: "0", count: max(0, 4 - hex.count)) + hex
                out += "\\u\(padded)"
            default:
                out.unicodeScalars.append(sc)
            }
        }
        out.append("\"")
    }
}

public struct JSONParseError: Error, Equatable, Sendable, CustomStringConvertible {
    public var message: String
    public var description: String { message }

    public init(_ message: String) {
        self.message = message
    }
}

public func parseJSON(_ input: String) throws(JSONParseError) -> JSONValue {
    var parser = JSONParser(bytes: Array(input.utf8))
    let val = try parser.parseValue()
    parser.skipWhitespace()
    if parser.pos != parser.bytes.count {
        throw JSONParseError("trailing characters at byte \(parser.pos)")
    }
    return val
}

private struct JSONParser {
    let bytes: [UInt8]
    var pos: Int = 0

    mutating func skipWhitespace() {
        while pos < bytes.count {
            switch bytes[pos] {
            case 0x20, 0x09, 0x0D, 0x0A:
                pos += 1
            default:
                return
            }
        }
    }

    func peek() -> UInt8? {
        pos < bytes.count ? bytes[pos] : nil
    }

    mutating func parseValue() throws(JSONParseError) -> JSONValue {
        skipWhitespace()
        guard let b = peek()
        else {
            throw JSONParseError("unexpected end of JSON")
        }
        switch b {
        case UInt8(ascii: "n"):
            return try expectLiteral([UInt8]("null".utf8), value: .null)
        case UInt8(ascii: "t"):
            return try expectLiteral([UInt8]("true".utf8), value: .bool(true))
        case UInt8(ascii: "f"):
            return try expectLiteral([UInt8]("false".utf8), value: .bool(false))
        case UInt8(ascii: "\""):
            return .string(try parseString())
        case UInt8(ascii: "["):
            return try parseArray()
        case UInt8(ascii: "{"):
            return try parseObject()
        case UInt8(ascii: "-"), UInt8(ascii: "0")...UInt8(ascii: "9"):
            return try parseNumber()
        default:
            throw JSONParseError("unexpected JSON byte `\(Unicode.Scalar(b))`")
        }
    }

    mutating func expectLiteral(_ lit: [UInt8], value: JSONValue) throws(JSONParseError) -> JSONValue {
        guard pos + lit.count <= bytes.count,
            Array(bytes[pos..<(pos + lit.count)]) == lit
        else {
            throw JSONParseError("invalid literal at byte \(pos)")
        }
        pos += lit.count
        return value
    }

    mutating func parseString() throws(JSONParseError) -> String {
        guard peek() == UInt8(ascii: "\"")
        else {
            throw JSONParseError("expected `\"`")
        }
        pos += 1
        var utf8Buf: [UInt8] = []

        func flushUTF8(into out: inout String) throws(JSONParseError) {
            if utf8Buf.isEmpty { return }
            guard let decoded = String(bytes: utf8Buf, encoding: .utf8)
            else {
                throw JSONParseError("invalid UTF-8 in JSON string")
            }
            out += decoded
            utf8Buf.removeAll(keepingCapacity: true)
        }

        var out = ""
        while pos < bytes.count {
            let b = bytes[pos]
            if b == UInt8(ascii: "\"") {
                try flushUTF8(into: &out)
                pos += 1
                return out
            }
            if b == UInt8(ascii: "\\") {
                try flushUTF8(into: &out)
                pos += 1
                guard pos < bytes.count
                else {
                    throw JSONParseError("unterminated escape")
                }
                let esc = bytes[pos]
                pos += 1
                switch esc {
                case UInt8(ascii: "\""): out.append("\"")
                case UInt8(ascii: "\\"): out.append("\\")
                case UInt8(ascii: "/"): out.append("/")
                case UInt8(ascii: "b"): out.append("\u{08}")
                case UInt8(ascii: "f"): out.append("\u{0C}")
                case UInt8(ascii: "n"): out.append("\n")
                case UInt8(ascii: "r"): out.append("\r")
                case UInt8(ascii: "t"): out.append("\t")
                case UInt8(ascii: "u"):
                    let code = try parseHex4()
                    if (0xD800...0xDBFF).contains(code) {
                        if pos + 2 <= bytes.count
                            && bytes[pos] == UInt8(ascii: "\\")
                            && bytes[pos + 1] == UInt8(ascii: "u")
                        {
                            pos += 2
                            let low = try parseHex4()
                            let combined =
                                0x10000
                                + (((UInt32(code) - 0xD800) << 10) | (UInt32(low) - 0xDC00))
                            if let sc = Unicode.Scalar(combined) {
                                out.unicodeScalars.append(sc)
                            }
                        }
                    }
                    else if let sc = Unicode.Scalar(UInt32(code)) {
                        out.unicodeScalars.append(sc)
                    }
                default:
                    throw JSONParseError("unknown escape `\\\(Unicode.Scalar(esc))`")
                }
            }
            else {
                utf8Buf.append(b)
                pos += 1
            }
        }
        throw JSONParseError("unterminated JSON string")
    }

    mutating func parseHex4() throws(JSONParseError) -> UInt16 {
        guard pos + 4 <= bytes.count,
            let hex = String(bytes: bytes[pos..<(pos + 4)], encoding: .utf8)
        else {
            throw JSONParseError("incomplete \\u escape")
        }
        pos += 4
        guard let val = UInt16(hex, radix: 16)
        else {
            throw JSONParseError("invalid hex digits")
        }
        return val
    }

    mutating func parseNumber() throws(JSONParseError) -> JSONValue {
        let start = pos
        if peek() == UInt8(ascii: "-") { pos += 1 }
        while let p = peek(), p >= UInt8(ascii: "0") && p <= UInt8(ascii: "9") {
            pos += 1
        }
        var isFloat = false
        if peek() == UInt8(ascii: ".") {
            isFloat = true
            pos += 1
            while let p = peek(), p >= UInt8(ascii: "0") && p <= UInt8(ascii: "9") {
                pos += 1
            }
        }
        if let p = peek(), p == UInt8(ascii: "e") || p == UInt8(ascii: "E") {
            isFloat = true
            pos += 1
            if let s = peek(), s == UInt8(ascii: "+") || s == UInt8(ascii: "-") {
                pos += 1
            }
            while let d = peek(), d >= UInt8(ascii: "0") && d <= UInt8(ascii: "9") {
                pos += 1
            }
        }
        guard let str = String(bytes: bytes[start..<pos], encoding: .utf8)
        else {
            throw JSONParseError("invalid number")
        }
        if !isFloat, let n = Int64(str) {
            return .int(n)
        }
        guard let f = Double(str)
        else {
            throw JSONParseError("invalid JSON number `\(str)`")
        }
        return .number(f)
    }

    mutating func parseArray() throws(JSONParseError) -> JSONValue {
        pos += 1  // '['
        skipWhitespace()
        var items: [JSONValue] = []
        if peek() == UInt8(ascii: "]") {
            pos += 1
            return .array(items)
        }
        while true {
            items.append(try parseValue())
            skipWhitespace()
            switch peek() {
            case UInt8(ascii: ","):
                pos += 1
            case UInt8(ascii: "]"):
                pos += 1
                return .array(items)
            default:
                throw JSONParseError("expected `,` or `]` at byte \(pos)")
            }
        }
    }

    mutating func parseObject() throws(JSONParseError) -> JSONValue {
        pos += 1  // '{'
        skipWhitespace()
        var entries: [JSONEntry] = []
        if peek() == UInt8(ascii: "}") {
            pos += 1
            return .object(entries)
        }
        while true {
            skipWhitespace()
            let key = try parseString()
            skipWhitespace()
            guard peek() == UInt8(ascii: ":") else {
                throw JSONParseError("expected `:` after object key at byte \(pos)")
            }
            pos += 1
            let val = try parseValue()
            entries.append(JSONEntry(key, val))
            skipWhitespace()
            switch peek() {
            case UInt8(ascii: ","):
                pos += 1
            case UInt8(ascii: "}"):
                pos += 1
                return .object(entries)
            default:
                throw JSONParseError("expected `,` or `}` at byte \(pos)")
            }
        }
    }
}

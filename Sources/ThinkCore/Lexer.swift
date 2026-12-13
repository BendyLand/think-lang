public enum TokenKind: Equatable, Sendable, CustomStringConvertible {
    case ident(String)
    // Keywords
    case and
    case or
    case not
    case xor
    case distinct
    case inKw
    case isKw
    case from
    case all
    case any
    case no
    case one
    case find
    case whereKw
    case check
    case explain
    case assert
    case possible
    case use
    case given
    case without
    case contradicts
    case solve
    case symmetric
    case transitive
    // Operators & symbols
    case leftArrow   // <-
    case rightArrow  // ->
    case fatArrow    // =>
    case eqEq        // ==
    case notEq       // !=
    case ltEq        // <=
    case gtEq        // >=
    case lt          // <
    case gt          // >
    case assign      // =
    case plus        // +
    case pipe        // |
    case amp         // &
    case backslash   // \
    case colon       // :
    case question    // ?
    case comma       // ,
    case semi        // ;
    case lBracket    // [
    case rBracket    // ]
    case lBrace      // {
    case rBrace      // }
    case lParen      // (
    case rParen      // )
    case newline
    case eof

    public var description: String {
        switch self {
        case .ident(let s): "`\(s)`"
        case .and: "`and`"
        case .or: "`or`"
        case .not: "`not`"
        case .xor: "`xor`"
        case .distinct: "`distinct`"
        case .inKw: "`in`"
        case .isKw: "`is`"
        case .from: "`from`"
        case .all: "`all`"
        case .any: "`any`"
        case .no: "`no`"
        case .one: "`one`"
        case .find: "`find`"
        case .whereKw: "`where`"
        case .check: "`check`"
        case .explain: "`explain`"
        case .assert: "`assert`"
        case .possible: "`possible`"
        case .use: "`use`"
        case .given: "`given`"
        case .without: "`without`"
        case .contradicts: "`contradicts`"
        case .solve: "`solve`"
        case .symmetric: "`symmetric`"
        case .transitive: "`transitive`"
        case .leftArrow: "`<-`"
        case .rightArrow: "`->`"
        case .fatArrow: "`=>`"
        case .eqEq: "`==`"
        case .notEq: "`!=`"
        case .ltEq: "`<=`"
        case .gtEq: "`>=`"
        case .lt: "`<`"
        case .gt: "`>`"
        case .assign: "`=`"
        case .plus: "`+`"
        case .pipe: "`|`"
        case .amp: "`&`"
        case .backslash: "`\\`"
        case .colon: "`:`"
        case .question: "`?`"
        case .comma: "`,`"
        case .semi: "`;`"
        case .lBracket: "`[`"
        case .rBracket: "`]`"
        case .lBrace: "`{`"
        case .rBrace: "`}`"
        case .lParen: "`(`"
        case .rParen: "`)`"
        case .newline: "newline"
        case .eof: "end of file"
        }
    }
}

public struct Token: Equatable, Sendable {
    public var kind: TokenKind
    public var span: Span

    public init(kind: TokenKind, span: Span) {
        self.kind = kind
        self.span = span
    }
}

public struct SourceOverride: Equatable, Sendable {
    public var name: String
    public var source: String

    public init(name: String, source: String) {
        self.name = name
        self.source = source
    }
}

public struct Diagnostic: Error, Equatable, Sendable {
    public var message: String
    public var span: Span
    public var hint: String?
    public var isContradiction: Bool
    public var sourceOverride: SourceOverride?

    public init(
        message: String,
        span: Span,
        hint: String? = nil,
        isContradiction: Bool = false,
        sourceOverride: SourceOverride? = nil
    ) {
        self.message = message
        self.span = span
        self.hint = hint
        self.isContradiction = isContradiction
        self.sourceOverride = sourceOverride
    }

    public static func contradiction(_ message: String, span: Span) -> Diagnostic {
        Diagnostic(message: message, span: span, isContradiction: true)
    }

    public func withHint(_ hint: String) -> Diagnostic {
        var copy = self
        copy.hint = hint
        return copy
    }

    public func withSourceIfUnset(name: String, source: String) -> Diagnostic {
        if sourceOverride != nil { return self }
        var copy = self
        copy.sourceOverride = SourceOverride(name: name, source: source)
        return copy
    }

    public func render(defaultSourceName: String, defaultSource: String) -> String {
        let sourceName = sourceOverride?.name ?? defaultSourceName
        let source = sourceOverride?.source ?? defaultSource

        var out = "error: \(message)\n  --> \(sourceName):\(span.line):\(span.col)\n"
        if span.line > 0 {
            let lines = splitLines(source)
            if span.line - 1 < lines.count {
                let lineStr = lines[span.line - 1]
                let lineNum = String(span.line)
                let pad = String(repeating: " ", count: lineNum.count)
                out += "   \(pad) |\n"
                out += "   \(lineNum) | \(lineStr)\n"
                let caretOffset = max(0, span.col - 1)
                out += "   \(pad) | \(String(repeating: " ", count: caretOffset))^\n"
            }
        }
        if let hint {
            out += "   = hint: \(hint)\n"
        }
        return out
    }
}

public enum Lexer {
    private static func isIdentStart(_ sc: Unicode.Scalar) -> Bool {
        (sc.value >= 65 && sc.value <= 90)
            || (sc.value >= 97 && sc.value <= 122)
            || sc == "_"
    }

    private static func isAsciiDigit(_ sc: Unicode.Scalar) -> Bool {
        sc.value >= 48 && sc.value <= 57
    }

    private static func isIdentContinue(_ sc: Unicode.Scalar) -> Bool {
        isIdentStart(sc) || isAsciiDigit(sc)
    }

    public static func lex(_ source: String) throws(Diagnostic) -> [Token] {
        let chars = Array(source.unicodeScalars)
        var pos = 0
        var line = 1
        var col = 1
        var tokens: [Token] = []

        // Support executable shebangs (`#!/usr/bin/env think`)
        if chars.count >= 2 && chars[0] == "#" && chars[1] == "!" {
            while pos < chars.count && chars[pos] != "\n" {
                pos += 1
                col += 1
            }
        }

        while pos < chars.count {
            let ch = chars[pos]
            let span = Span(line: line, col: col)

            switch ch {
            case " ", "\t", "\r":
                pos += 1
                col += 1

            case "\n":
                if let last = tokens.last, last.kind != .newline {
                    tokens.append(Token(kind: .newline, span: span))
                }
                pos += 1
                line += 1
                col = 1

            case "#":
                while pos < chars.count && chars[pos] != "\n" {
                    pos += 1
                    col += 1
                }

            case "\"":
                pos += 1
                col += 1
                var buf = ""
                var closed = false
                while pos < chars.count {
                    let c = chars[pos]
                    if c == "\"" {
                        pos += 1
                        col += 1
                        closed = true
                        break
                    }
                    if c == "\n" {
                        throw Diagnostic(message: "unterminated quoted data literal", span: span)
                    }
                    if c == "\\" && pos + 1 < chars.count {
                        pos += 1
                        col += 1
                        buf.unicodeScalars.append(chars[pos])
                    }
                    else {
                        buf.unicodeScalars.append(c)
                    }
                    pos += 1
                    col += 1
                }
                if !closed {
                    throw Diagnostic(message: "unterminated quoted data literal", span: span)
                }
                if buf.isEmpty {
                    throw Diagnostic(message: "data literal cannot be empty", span: span)
                }
                tokens.append(Token(kind: .ident(buf), span: span))

            case "<":
                if pos + 1 < chars.count && chars[pos + 1] == "-" {
                    tokens.append(Token(kind: .leftArrow, span: span))
                    pos += 2
                    col += 2
                }
                else if pos + 1 < chars.count && chars[pos + 1] == "=" {
                    tokens.append(Token(kind: .ltEq, span: span))
                    pos += 2
                    col += 2
                }
                else {
                    tokens.append(Token(kind: .lt, span: span))
                    pos += 1
                    col += 1
                }

            case "-":
                if pos + 1 < chars.count && chars[pos + 1] == ">" {
                    tokens.append(Token(kind: .rightArrow, span: span))
                    pos += 2
                    col += 2
                }
                else {
                    throw Diagnostic(
                        message:
                            "unexpected `-` (Think has no numeric primitives; did you mean `->`, `<-`, or `\\` for set difference?)",
                        span: span
                    )
                }

            case "=":
                if pos + 1 < chars.count && chars[pos + 1] == "=" {
                    tokens.append(Token(kind: .eqEq, span: span))
                    pos += 2
                    col += 2
                }
                else if pos + 1 < chars.count && chars[pos + 1] == ">" {
                    tokens.append(Token(kind: .fatArrow, span: span))
                    pos += 2
                    col += 2
                }
                else {
                    tokens.append(Token(kind: .assign, span: span))
                    pos += 1
                    col += 1
                }

            case "!":
                if pos + 1 < chars.count && chars[pos + 1] == "=" {
                    tokens.append(Token(kind: .notEq, span: span))
                    pos += 2
                    col += 2
                }
                else {
                    throw Diagnostic(
                        message: "unexpected `!` (use `not` for logical negation or `!=` for inequality)",
                        span: span
                    )
                }

            case ">":
                if pos + 1 < chars.count && chars[pos + 1] == "=" {
                    tokens.append(Token(kind: .gtEq, span: span))
                    pos += 2
                    col += 2
                }
                else {
                    tokens.append(Token(kind: .gt, span: span))
                    pos += 1
                    col += 1
                }

            case "+":
                tokens.append(Token(kind: .plus, span: span))
                pos += 1
                col += 1
            case "|":
                tokens.append(Token(kind: .pipe, span: span))
                pos += 1
                col += 1
            case "&":
                tokens.append(Token(kind: .amp, span: span))
                pos += 1
                col += 1
            case "\\":
                tokens.append(Token(kind: .backslash, span: span))
                pos += 1
                col += 1
            case ":":
                tokens.append(Token(kind: .colon, span: span))
                pos += 1
                col += 1
            case "?":
                tokens.append(Token(kind: .question, span: span))
                pos += 1
                col += 1
            case ",":
                tokens.append(Token(kind: .comma, span: span))
                pos += 1
                col += 1
            case ";":
                tokens.append(Token(kind: .semi, span: span))
                pos += 1
                col += 1
            case "[":
                tokens.append(Token(kind: .lBracket, span: span))
                pos += 1
                col += 1
            case "]":
                tokens.append(Token(kind: .rBracket, span: span))
                pos += 1
                col += 1
            case "{":
                tokens.append(Token(kind: .lBrace, span: span))
                pos += 1
                col += 1
            case "}":
                tokens.append(Token(kind: .rBrace, span: span))
                pos += 1
                col += 1
            case "(":
                tokens.append(Token(kind: .lParen, span: span))
                pos += 1
                col += 1
            case ")":
                tokens.append(Token(kind: .rParen, span: span))
                pos += 1
                col += 1

            case let c where isIdentStart(c) || isAsciiDigit(c):
                var ident = ""
                while pos < chars.count {
                    let cur = chars[pos]
                    if isIdentContinue(cur) {
                        ident.unicodeScalars.append(cur)
                        pos += 1
                        col += 1
                    }
                    else if cur == "-" && pos + 1 < chars.count && isIdentContinue(chars[pos + 1]) {
                        ident.unicodeScalars.append(cur)
                        pos += 1
                        col += 1
                    }
                    else {
                        break
                    }
                }
                let kind: TokenKind =
                    switch ident {
                    case "and": .and
                    case "or": .or
                    case "not": .not
                    case "xor": .xor
                    case "distinct": .distinct
                    case "in": .inKw
                    case "is": .isKw
                    case "from": .from
                    case "all": .all
                    case "any": .any
                    case "no", "none": .no
                    case "one": .one
                    case "find", "select": .find
                    case "where": .whereKw
                    case "check": .check
                    case "explain": .explain
                    case "assert": .assert
                    case "possible": .possible
                    case "use": .use
                    case "given": .given
                    case "without": .without
                    case "contradicts": .contradicts
                    case "solve": .solve
                    case "symmetric": .symmetric
                    case "transitive": .transitive
                    default: .ident(ident)
                    }
                tokens.append(Token(kind: kind, span: span))

            default:
                throw Diagnostic(message: "unexpected character `\(ch)`", span: span)
            }
        }

        tokens.append(Token(kind: .eof, span: Span(line: line, col: col)))
        return tokens
    }
}

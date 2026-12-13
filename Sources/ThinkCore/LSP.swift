import Foundation

#if canImport(Glibc)
    import Glibc
#elseif canImport(Musl)
    import Musl
#elseif canImport(Darwin)
    import Darwin
#endif

/// Zero-dependency Language Server Protocol (LSP) server for Think (`think --lsp`).
/// Provides live diagnostics (syntax, unknown symbols, logical contradictions),
/// hover Knowledge Base inspection, go-to-definition, document symbols, and completions.
public enum LSP {
    private struct DocState {
        var text: String
        var path: String?
        var engine: Engine
    }

    public struct RPCIOError: Error, CustomStringConvertible, Sendable {
        public var message: String
        public var description: String { message }
    }

    public static func run() throws(RPCIOError) {
        var reader = BufferedFDReader(fd: STDIN_FILENO)
        var docs: [String: DocState] = [:]
        var shutdownRequested = false

        while let msg = try readRPCMessage(from: &reader) {
            let method = msg["method"]?.stringValue ?? ""
            let id = msg["id"]

            switch method {
            case "initialize":
                let result = JSONValue.obj([
                    (
                        "capabilities",
                        .obj([
                            ("positionEncoding", .string("utf-16")),
                            ("textDocumentSync", .int(1)),
                            ("hoverProvider", .bool(true)),
                            ("definitionProvider", .bool(true)),
                            ("documentSymbolProvider", .bool(true)),
                            (
                                "completionProvider",
                                .obj([
                                    (
                                        "triggerCharacters",
                                        .array([
                                            .string(":"),
                                            .string(" "),
                                            .string("{"),
                                            .string("["),
                                        ])
                                    )
                                ])
                            ),
                        ])
                    ),
                    (
                        "serverInfo",
                        .obj([
                            ("name", .string("think-lsp")),
                            ("version", .string("0.2.0")),
                        ])
                    ),
                ])
                if let reqID = id {
                    try sendResponse(id: reqID, result: result)
                }

            case "initialized":
                break

            case "shutdown":
                shutdownRequested = true
                if let reqID = id {
                    try sendResponse(id: reqID, result: .null)
                }

            case "exit":
                _ = shutdownRequested
                return

            case "textDocument/didOpen":
                if let td = msg["params"]?["textDocument"],
                    let uri = td["uri"]?.stringValue,
                    let text = td["text"]?.stringValue
                {
                    try updateDocument(uri: uri, text: text, docs: &docs)
                }

            case "textDocument/didChange":
                if let params = msg["params"],
                    let uri = params["textDocument"]?["uri"]?.stringValue,
                    let changes = params["contentChanges"]?.arrayValue,
                    let lastText = changes.last?["text"]?.stringValue
                {
                    try updateDocument(uri: uri, text: lastText, docs: &docs)
                }

            case "textDocument/didSave":
                if let params = msg["params"],
                    let uri = params["textDocument"]?["uri"]?.stringValue
                {
                    if let text = params["text"]?.stringValue {
                        try updateDocument(uri: uri, text: text, docs: &docs)
                    }
                    else if let existing = docs[uri]?.text {
                        try updateDocument(uri: uri, text: existing, docs: &docs)
                    }
                }

            case "textDocument/didClose":
                if let uri = msg["params"]?["textDocument"]?["uri"]?.stringValue {
                    docs.removeValue(forKey: uri)
                    try sendNotification(
                        method: "textDocument/publishDiagnostics",
                        params: .obj([
                            ("uri", .string(uri)),
                            ("diagnostics", .array([])),
                        ])
                    )
                }

            case "textDocument/hover":
                if let reqID = id {
                    let resp = handleHover(msg: msg, docs: &docs)
                    try sendResponse(id: reqID, result: resp)
                }

            case "textDocument/definition":
                if let reqID = id {
                    try sendResponse(id: reqID, result: handleDefinition(msg: msg, docs: docs))
                }

            case "textDocument/documentSymbol":
                if let reqID = id {
                    try sendResponse(
                        id: reqID,
                        result: handleDocumentSymbols(msg: msg, docs: docs)
                    )
                }

            case "textDocument/completion":
                if let reqID = id {
                    try sendResponse(id: reqID, result: handleCompletion(msg: msg, docs: docs))
                }

            default:
                if let reqID = id {
                    try sendError(id: reqID, code: -32601, message: "Method not found")
                }
            }
        }
    }

    private static func updateDocument(
        uri: String,
        text: String,
        docs: inout [String: DocState]
    ) throws(RPCIOError) {
        let path = uriToPath(uri)
        let (engine, diags) = analyzeSource(text, filePath: path)
        let lspDiags = diags.map { diagnosticToLSP($0, text: text) }
        docs[uri] = DocState(text: text, path: path, engine: engine)

        try sendNotification(
            method: "textDocument/publishDiagnostics",
            params: .obj([
                ("uri", .string(uri)),
                ("diagnostics", .array(lspDiags)),
            ])
        )
    }

    public static func analyzeSource(_ text: String, filePath: String? = nil) -> (Engine, [Diagnostic]) {
        var engine = Engine()
        if let p = filePath {
            engine.setCurrentFile(p)
        }

        var diags: [Diagnostic] = []
        do {
            let stmts = try Parser.parse(text)
            for stmt in stmts {
                var snapshot = engine
                do {
                    try snapshot.executeStmt(stmt)
                    engine = snapshot
                }
                catch {
                    diags.append(error)
                }
            }
            do {
                try engine.ensureMaterialized()
            }
            catch {
                diags.append(error)
            }
        }
        catch {
            let errLine = error.span.line
            diags.append(error)

            // Recover valid statements before `errLine` so hover & completions stay live mid-edit!
            if errLine > 1 {
                let prefix = splitLines(text).prefix(errLine - 1).joined(separator: "\n")
                if let stmts = try? Parser.parse(prefix) {
                    for stmt in stmts {
                        var snapshot = engine
                        do {
                            try snapshot.executeStmt(stmt)
                            engine = snapshot
                        }
                        catch {}
                    }
                    try? engine.ensureMaterialized()
                }
            }
        }

        return (engine, diags)
    }

    private static func diagnosticToLSP(_ diag: Diagnostic, text: String) -> JSONValue {
        let line0 = max(0, diag.span.line - 1)
        let col0 = max(0, diag.span.col - 1)
        let endCol0 = findTokenEndCol(text: text, line0: line0, col0: col0)

        var fullMsg = diag.message
        if let other = diag.sourceOverride {
            fullMsg = "(in `\(other.name)`:\(diag.span.line):\(diag.span.col)) \(fullMsg)"
        }
        if let hint = diag.hint {
            fullMsg += "\nhint: \(hint)"
        }

        return .obj([
            ("range", lspRange(startLine: line0, startCol: col0, endLine: line0, endCol: endCol0)),
            ("severity", .int(1)),
            ("source", .string("think")),
            ("message", .string(fullMsg)),
        ])
    }

    private static func handleHover(msg: JSONValue, docs: inout [String: DocState]) -> JSONValue {
        guard let (uri, line, col) = extractPosition(msg),
            var doc = docs[uri],
            let (word, startCol, endCol) = wordAtPosition(text: doc.text, line0: line, col0: col)
        else {
            return .null
        }

        let markdown = doc.engine.describeSymbolMarkdown(word) ?? keywordHoverDocs(word)
        docs[uri] = doc

        guard let md = markdown else { return .null }

        return .obj([
            (
                "contents",
                .obj([
                    ("kind", .string("markdown")),
                    ("value", .string(md)),
                ])
            ),
            ("range", lspRange(startLine: line, startCol: startCol, endLine: line, endCol: endCol)),
        ])
    }

    private static func handleDefinition(msg: JSONValue, docs: [String: DocState]) -> JSONValue {
        guard let (uri, line, col) = extractPosition(msg),
            let doc = docs[uri],
            let (word, _, _) = wordAtPosition(text: doc.text, line0: line, col0: col),
            let def = doc.engine.symbolDefs[word]
        else {
            return .null
        }

        let targetURI = def.file.map(pathToURI) ?? uri
        let line0 = max(0, def.span.line - 1)
        let col0 = max(0, def.span.col - 1)
        let endCol0 = col0 + def.name.unicodeScalars.count

        return .obj([
            ("uri", .string(targetURI)),
            ("range", lspRange(startLine: line0, startCol: col0, endLine: line0, endCol: endCol0)),
        ])
    }

    private static func handleDocumentSymbols(msg: JSONValue, docs: [String: DocState]) -> JSONValue {
        guard let uri = msg["params"]?["textDocument"]?["uri"]?.stringValue,
            let doc = docs[uri]
        else {
            return .array([])
        }

        struct SeenSym: Hashable {
            var name: String
            var kind: DefKind
        }

        var seen: Set<SeenSym> = []
        var symbols: [JSONValue] = []
        let canonDoc = doc.path.flatMap { canonicalizePath($0) }

        for sym in doc.engine.docSymbols {
            if let symFile = sym.file, let canonDoc, symFile != canonDoc {
                continue
            }
            if !seen.insert(SeenSym(name: sym.name, kind: sym.kind)).inserted {
                continue
            }
            let kindNum: Int64 =
                switch sym.kind {
                case .data: 23
                case .variable: 13
                case .set: 18
                case .concept: 11
                case .compose: 5
                case .action: 12
                }
            let line0 = max(0, sym.span.line - 1)
            let col0 = max(0, sym.span.col - 1)
            let endCol0 = col0 + sym.name.unicodeScalars.count
            let range = lspRange(startLine: line0, startCol: col0, endLine: line0, endCol: endCol0)

            symbols.append(
                .obj([
                    ("name", .string(sym.name)),
                    ("kind", .int(kindNum)),
                    ("range", range),
                    ("selectionRange", range),
                ])
            )
        }

        return .array(symbols)
    }

    private static func handleCompletion(msg: JSONValue, docs: [String: DocState]) -> JSONValue {
        let uri = msg["params"]?["textDocument"]?["uri"]?.stringValue
        var items: [JSONValue] = []

        if let uri, let doc = docs[uri] {
            for (label, kind, detail) in doc.engine.completionItems() {
                let lspKind: Int64 =
                    switch kind {
                    case .data: 22
                    case .variable: 6
                    case .set: 19
                    case .concept: 8
                    case .compose: 7
                    case .action: 3
                    }
                items.append(
                    .obj([
                        ("label", .string(label)),
                        ("kind", .int(lspKind)),
                        ("detail", .string(detail)),
                    ])
                )
            }
        }

        let keywords: [(String, String)] = [
            ("find", "Declarative query: find X in domain where ..."),
            ("where", "Filter clause in find / solve"),
            ("solve", "Synthesize relation: solve rel: dom -> codom where ..."),
            ("given", "Scoped what-if block: given { ... }"),
            ("without", "Retract fact: without x <- label"),
            ("contradicts", "Test contradiction: contradicts { ... }"),
            ("explain", "Step-by-step proof tree"),
            ("assert", "Self-checking assertion"),
            ("possible", "Enumerate valid + compositions"),
            ("use", "Import script: use \"file.th\""),
            ("symmetric", "Symmetric binary relation trait"),
            ("transitive", "Transitive binary relation trait"),
            ("distinct", "Pairwise distinctness modifier"),
            ("all", "Universal quantifier: all X in dom: ..."),
            ("any", "Existential quantifier: any X in dom: ..."),
            ("no", "Negative quantifier: no X in dom: ..."),
            ("one", "Unique quantifier: one X in dom: ..."),
            ("and", "Logical conjunction"),
            ("or", "Logical disjunction"),
            ("not", "Logical negation"),
            ("xor", "Exclusive disjunction"),
            ("in", "Domain / set membership"),
        ]

        for (kw, detail) in keywords {
            items.append(
                .obj([
                    ("label", .string(kw)),
                    ("kind", .int(14)),
                    ("detail", .string(detail)),
                ])
            )
        }

        return .array(items)
    }

    private static func keywordHoverDocs(_ word: String) -> String? {
        switch word {
        case "given":
            "**`given { ... }`** — Scoped hypothetical (*what-if*) block.\n\nForks the Knowledge Base, runs temporary facts/retractions (`without`) and queries inside `{ ... }`, then rolls back cleanly."
        case "without":
            "**`without`** — Retracts a direct label (`without alice <- associate`) or ground action fact (`without edge: a -> b`), typically inside a `given { ... }` scenario."
        case "contradicts":
            "**`contradicts { ... }`** — Evaluates to `true` iff executing `{ ... }` in a forked Knowledge Base violates a constraint or composition rule."
        case "solve":
            "**`solve rel: domain -> [distinct] codomain where <expr>`** — Synthesizes a relation mapping each element of `domain` to `codomain` satisfying `<expr>` and all global constraints."
        case "symmetric":
            "**`symmetric <action>`** — Declares a binary relation as symmetric (`R: A -> B` implies `R: B -> A`)."
        case "transitive":
            "**`transitive <action>`** — Declares a binary relation as transitive (`R: A -> B` and `R: B -> C` implies `R: A -> C`)."
        case "use":
            "**`use \"path.th\"`** — Imports declarations, facts, and rules from another `.th` file (resolved relative to the current script)."
        case "no", "none":
            "**`no X in domain: <expr>`** — Holds iff zero elements in `domain` satisfy `<expr>`."
        case "one":
            "**`one X in domain: <expr>`** — Exact uniqueness quantifier; holds iff exactly one element in `domain` satisfies `<expr>`."
        default:
            nil
        }
    }

    // MARK: - Position & URI Utilities

    private static func extractPosition(_ msg: JSONValue) -> (String, Int, Int)? {
        guard let params = msg["params"],
            let uri = params["textDocument"]?["uri"]?.stringValue,
            let pos = params["position"],
            let line = pos["line"]?.intValue,
            let col = pos["character"]?.intValue
        else {
            return nil
        }
        return (uri, line, col)
    }

    private static func isAsciiWordBase(_ sc: Unicode.Scalar) -> Bool {
        (sc.value >= 65 && sc.value <= 90)
            || (sc.value >= 97 && sc.value <= 122)
            || (sc.value >= 48 && sc.value <= 57)
            || sc == "_"
    }

    private static func wordAtPosition(
        text: String,
        line0: Int,
        col0: Int
    ) -> (String, Int, Int)? {
        let lines = splitLines(text)
        guard line0 >= 0 && line0 < lines.count else { return nil }
        let chars = Array(lines[line0].unicodeScalars)
        if chars.isEmpty { return nil }
        let idx = min(col0, chars.count - 1)

        func isWordChar(_ i: Int) -> Bool {
            let c = chars[i]
            if isAsciiWordBase(c) { return true }
            if c == "-" && i > 0 && i + 1 < chars.count
                && isAsciiWordBase(chars[i - 1]) && isAsciiWordBase(chars[i + 1])
            {
                return true
            }
            return false
        }

        func extractSpan(_ pivot: Int) -> (String, Int, Int) {
            var start = pivot
            while start > 0 && isWordChar(start - 1) {
                start -= 1
            }
            var end = pivot + 1
            while end < chars.count && isWordChar(end) {
                end += 1
            }
            var word = ""
            for sc in chars[start..<end] {
                word.unicodeScalars.append(sc)
            }
            return (word, start, end)
        }

        if !isWordChar(idx) {
            if idx > 0 && isWordChar(idx - 1) {
                return extractSpan(idx - 1)
            }
            return nil
        }
        return extractSpan(idx)
    }

    private static func findTokenEndCol(text: String, line0: Int, col0: Int) -> Int {
        let lines = splitLines(text)
        guard line0 >= 0 && line0 < lines.count else { return col0 + 1 }
        let chars = Array(lines[line0].unicodeScalars)
        if col0 >= chars.count { return col0 + 1 }
        var end = col0 + 1
        while end < chars.count && (isAsciiWordBase(chars[end]) || chars[end] == "-") {
            end += 1
        }
        return end
    }

    private static func lspRange(
        startLine: Int,
        startCol: Int,
        endLine: Int,
        endCol: Int
    ) -> JSONValue {
        .obj([
            (
                "start",
                .obj([
                    ("line", .int(Int64(startLine))),
                    ("character", .int(Int64(startCol))),
                ])
            ),
            (
                "end",
                .obj([
                    ("line", .int(Int64(endLine))),
                    ("character", .int(Int64(endCol))),
                ])
            ),
        ])
    }

    private static func uriToPath(_ uri: String) -> String? {
        guard uri.hasPrefix("file://") else { return nil }
        let raw = Array(uri.dropFirst("file://".count).utf8)
        var bytes: [UInt8] = []
        bytes.reserveCapacity(raw.count)
        var i = 0
        while i < raw.count {
            if raw[i] == UInt8(ascii: "%") && i + 2 < raw.count,
                let hexStr = String(bytes: raw[(i + 1)...(i + 2)], encoding: .utf8),
                let val = UInt8(hexStr, radix: 16)
            {
                bytes.append(val)
                i += 3
                continue
            }
            bytes.append(raw[i])
            i += 1
        }
        return String(bytes: bytes, encoding: .utf8)
    }

    private static func pathToURI(_ path: String) -> String {
        var encoded = "file://"
        for sc in path.unicodeScalars {
            switch sc {
            case " ": encoded += "%20"
            case "#": encoded += "%23"
            case "%": encoded += "%25"
            default: encoded.unicodeScalars.append(sc)
            }
        }
        return encoded
    }

    // MARK: - JSON-RPC 2.0 Framing

    private struct BufferedFDReader {
        let fd: Int32
        var buf: [UInt8] = Array(repeating: 0, count: 4096)
        var pos: Int = 0
        var len: Int = 0

        mutating func readByte() throws(RPCIOError) -> UInt8? {
            if pos >= len {
                let n = buf.withUnsafeMutableBytes { ptr in
                    read(fd, ptr.baseAddress!, ptr.count)
                }
                if n == 0 { return nil }
                if n < 0 {
                    throw RPCIOError(message: String(cString: strerror(errno)))
                }
                pos = 0
                len = n
            }
            let b = buf[pos]
            pos += 1
            return b
        }

        mutating func readLine() throws(RPCIOError) -> String? {
            var lineBytes: [UInt8] = []
            while let b = try readByte() {
                lineBytes.append(b)
                if b == UInt8(ascii: "\n") { break }
            }
            if lineBytes.isEmpty { return nil }
            guard let s = String(bytes: lineBytes, encoding: .utf8)
            else {
                throw RPCIOError(message: "invalid UTF-8 in RPC header")
            }
            return s
        }

        mutating func readExact(count: Int) throws(RPCIOError) -> [UInt8] {
            var out: [UInt8] = []
            out.reserveCapacity(count)
            while out.count < count {
                guard let b = try readByte() else {
                    throw RPCIOError(message: "unexpected EOF reading RPC body")
                }
                out.append(b)
            }
            return out
        }
    }

    private static func readRPCMessage(
        from reader: inout BufferedFDReader
    ) throws(RPCIOError) -> JSONValue? {
        var contentLength: Int?
        while true {
            guard let line = try reader.readLine() else {
                return nil
            }
            let trimmed = line.trimmingCharacters(in: .whitespacesAndNewlines)
            if trimmed.isEmpty { break }
            if let colonIdx = trimmed.firstIndex(of: ":") {
                let key = trimmed[..<colonIdx].trimmingCharacters(in: .whitespaces)
                let val = trimmed[trimmed.index(after: colonIdx)...]
                    .trimmingCharacters(in: .whitespaces)
                if key.lowercased() == "content-length" {
                    contentLength = Int(val)
                }
            }
        }

        guard let len = contentLength else { return nil }
        let bytes = try reader.readExact(count: len)
        guard let body = String(bytes: bytes, encoding: .utf8)
        else {
            throw RPCIOError(message: "invalid UTF-8 in RPC payload")
        }
        do {
            return try parseJSON(body)
        }
        catch {
            throw RPCIOError(message: error.description)
        }
    }

    private static func sendRPCPayload(_ payload: JSONValue) throws(RPCIOError) {
        let body = payload.toCompactString()
        let frame = "Content-Length: \(body.utf8.count)\r\n\r\n\(body)"
        let bytes = Array(frame.utf8)
        var written = 0
        while written < bytes.count {
            let n = bytes.withUnsafeBytes { ptr in
                write(STDOUT_FILENO, ptr.baseAddress!.advanced(by: written), bytes.count - written)
            }
            if n < 0 {
                throw RPCIOError(message: String(cString: strerror(errno)))
            }
            written += n
        }
    }

    private static func sendResponse(id: JSONValue, result: JSONValue) throws(RPCIOError) {
        try sendRPCPayload(
            .obj([
                ("jsonrpc", .string("2.0")),
                ("id", id),
                ("result", result),
            ])
        )
    }

    private static func sendError(id: JSONValue, code: Int64, message: String) throws(RPCIOError) {
        try sendRPCPayload(
            .obj([
                ("jsonrpc", .string("2.0")),
                ("id", id),
                (
                    "error",
                    .obj([
                        ("code", .int(code)),
                        ("message", .string(message)),
                    ])
                ),
            ])
        )
    }

    private static func sendNotification(method: String, params: JSONValue) throws(RPCIOError) {
        try sendRPCPayload(
            .obj([
                ("jsonrpc", .string("2.0")),
                ("method", .string(method)),
                ("params", params),
            ])
        )
    }
}

import Foundation
import ThinkCore

#if canImport(Glibc)
    import Glibc
#elseif canImport(Musl)
    import Musl
#elseif canImport(Darwin)
    import Darwin
#endif

private let usage = """
    Think v0.2.0 — A minimalist symbolic logic programming language

    Usage:
      think <script.th>...          Run one or more Think scripts
      think --inspect <script.th>   Run script and print full Knowledge Base summary
      think --json <script.th>      Run script and emit structured JSON output
      think --graph <script.th>     Export Knowledge Base ontology & relations as Mermaid
      think --dot <script.th>       Export Knowledge Base ontology & relations as Graphviz DOT
      think -i [script.th...]       Start interactive REPL (optionally preloading scripts)
      think --lsp                   Run Language Server Protocol (LSP) server over stdio
      think                         Start interactive REPL

    Options:
      -i, --interactive             Enter interactive REPL after running script(s)
      -s, --inspect                 Display Knowledge Base & inferred relations summary
      -j, --json                    Emit results (and KB when --inspect is set) as JSON
      -g, --graph, --mermaid        Emit Knowledge Base graph in Mermaid flowchart format
          --dot                     Emit Knowledge Base graph in Graphviz DOT format
          --lsp                     Start Think Language Server (stdin/stdout)
      -h, --help                    Print this help message
      -V, --version                 Print version

    """

private enum OutputFormat: Equatable {
    case human
    case json
    case mermaid
    case dot
}

private func emitJSONError(
    path: String,
    message: String,
    line: Int,
    col: Int,
    hint: String?
) {
    var errFields: [(String, JSONValue)] = [
        ("file", .string(path)),
        ("message", .string(message)),
        ("line", .int(Int64(line))),
        ("col", .int(Int64(col))),
    ]
    if let hint {
        errFields.append(("hint", .string(hint)))
    }
    let payload = JSONValue.obj([
        ("ok", .bool(false)),
        ("error", .obj(errFields)),
    ])
    print(payload.toPrettyString())
}

private func runSingleFile(
    path: String,
    engine: inout Engine,
    inspect: Bool,
    showAutoSummary: Bool,
    format: OutputFormat
) -> Bool {
    let source: String
    do {
        source = try String(contentsOfFile: path, encoding: .utf8)
    }
    catch {
        let msg = "failed to read `\(path)`: \(error)"
        if format == .json {
            emitJSONError(path: path, message: msg, line: 0, col: 0, hint: nil)
        }
        else {
            eprintln("error: \(msg)")
        }
        return false
    }

    engine.setCurrentFile(path)

    let stmts: [Stmt]
    do {
        stmts = try Parser.parse(source)
    }
    catch {
        if format == .json {
            emitJSONError(
                path: error.sourceOverride?.name ?? path,
                message: error.message,
                line: error.span.line,
                col: error.span.col,
                hint: error.hint
            )
        }
        else {
            eprint(error.render(defaultSourceName: path, defaultSource: source))
        }
        return false
    }

    let outputs: [ExecOutput]
    do {
        outputs = try engine.executeProgram(stmts)
    }
    catch {
        if format == .json {
            emitJSONError(
                path: error.sourceOverride?.name ?? path,
                message: error.message,
                line: error.span.line,
                col: error.span.col,
                hint: error.hint
            )
        }
        else {
            eprint(error.render(defaultSourceName: path, defaultSource: source))
        }
        return false
    }

    switch format {
    case .json:
        var root: [(String, JSONValue)] = [
            ("ok", .bool(true)),
            ("file", .string(path)),
            ("outputs", .array(outputs.map { $0.toJSON() })),
        ]
        if inspect || outputs.isEmpty {
            if let kb = try? engine.kbToJSON() {
                root.append(("kb", kb))
            }
        }
        print(JSONValue.obj(root).toPrettyString())

    case .mermaid:
        do {
            print(try engine.formatMermaid())
        }
        catch {
            eprint(error.render(defaultSourceName: path, defaultSource: source))
            return false
        }

    case .dot:
        do {
            print(try engine.formatDot())
        }
        catch {
            eprint(error.render(defaultSourceName: path, defaultSource: source))
            return false
        }

    case .human:
        if !outputs.isEmpty {
            for out in outputs {
                print(out.formatHuman())
            }
            if inspect {
                print("\n─────────────────────────────────────────")
                if let summary = try? engine.formatSummary(), !summary.isEmpty {
                    print(summary)
                }
            }
        }
        else if showAutoSummary || inspect {
            if let summary = try? engine.formatSummary(), !summary.isEmpty {
                print(summary)
            }
        }
    }

    return true
}

@main
struct ThinkCLI {
    static func main() {
        let args = Array(CommandLine.arguments.dropFirst())

        var interactive = false
        var inspect = false
        var lspMode = false
        var format: OutputFormat = .human
        var scriptPaths: [String] = []

        for arg in args {
            switch arg {
            case "-h", "--help":
                print(usage, terminator: "")
                exit(0)
            case "-V", "--version":
                print("think 0.2.0")
                exit(0)
            case "--lsp":
                lspMode = true
            case "-i", "--interactive":
                interactive = true
            case "-s", "--inspect", "--summary":
                inspect = true
            case "-j", "--json":
                format = .json
            case "-g", "--graph", "--mermaid", "--graph=mermaid":
                format = .mermaid
            case "--dot", "--graph=dot":
                format = .dot
            case let other where other.hasPrefix("-"):
                eprint("error: unknown option `\(other)`\n\n\(usage)")
                exit(2)
            default:
                scriptPaths.append(arg)
            }
        }

        if lspMode {
            do {
                try LSP.run()
                exit(0)
            }
            catch {
                eprintln("error: LSP server failed: \(error)")
                exit(1)
            }
        }

        if scriptPaths.isEmpty {
            interactive = true
        }

        if interactive {
            var engine = Engine()
            for path in scriptPaths {
                if !runSingleFile(
                    path: path,
                    engine: &engine,
                    inspect: inspect,
                    showAutoSummary: false,
                    format: .human
                ) {
                    exit(1)
                }
            }
            REPL.run(engine: engine)
        }
        else {
            let multi = scriptPaths.count > 1 && format == .human
            for (idx, path) in scriptPaths.enumerated() {
                if multi {
                    if idx > 0 { print() }
                    print("═══ \(path) ═══")
                }
                var engine = Engine()
                if !runSingleFile(
                    path: path,
                    engine: &engine,
                    inspect: inspect,
                    showAutoSummary: true,
                    format: format
                ) {
                    exit(1)
                }
            }
        }
    }
}

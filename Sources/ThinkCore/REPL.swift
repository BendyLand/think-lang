import Foundation

#if canImport(Glibc)
    import Glibc
#elseif canImport(Musl)
    import Musl
#elseif canImport(Darwin)
    import Darwin
#endif

public func eprint(_ text: String) {
    FileHandle.standardError.write(Data(text.utf8))
}

public func eprintln(_ text: String) {
    FileHandle.standardError.write(Data((text + "\n").utf8))
}

public enum REPL {
    private static let helpText = """
        Think Interactive Shell — Quick Reference
        ─────────────────────────────────────────
          Declarations, Imports & Sets:
            use "policy.th"                   Import another Think script
            person                            Create raw symbolic data
            associate <- employee             Assign data/label to a variable
            [ intern, associate, manager ]    Create an ordered group (intern < associate < manager)
            { alice, bob } <- associate       Assign data to an unordered group
            staff = { alice, bob, carol }     Define a named set
            eligible = (staff | legal) \\ mgr  Combine sets with `|` (union), `&` (intersect), `\\` (diff)
            timmy <- alice + bob              Compose a variable from parts

          Rules, Traits & Constraints:
            employee = not employer           Constraint on existing data/variable
            leadership = manager or company   Derived concept on a new name
            child = parent + distinct parent  Composition rule
            likes: alice -> bob               Ground action fact
            manages: A -> B = A > B           Parameterized action rule
            symmetric friends                 Symmetric binary relation trait
            transitive reaches                Transitive binary relation trait

          Queries, Hypotheticals & Solver:
            ? pays: company -> associate      Check if true/false (or solve unbound vars)
            ? contradicts { bob <- employer } Test whether hypothetical facts violate constraints
            given { alice <- manager; ? ... } Run "what-if" scenario in an isolated fork
            without alice <- associate        Retract a fact (e.g. inside `given { ... }`)
            find X in employee where X > associate
                                              Declarative LINQ/SQL-style search
            solve assigned: day -> distinct eng where ...
                                              Synthesize a relation satisfying constraints
            explain can_promote: manager -> associate
                                              Show step-by-step reasoning proof (with witnesses)
            possible child                    List valid combinations for a `+` rule
            Quantifiers: `all`, `any`, `no` (`none`), `one`

          REPL Commands:
            :kb         Inspect current knowledge base & inferred relations
            :json       Print current knowledge base as JSON
            :graph      Export knowledge base as a Mermaid flowchart
            :dot        Export knowledge base as Graphviz DOT
            :load PATH  Load a .th script into the session
            :reset      Clear the knowledge base
            :help       Show this help message
            :quit       Exit the shell

        """

    public static func run(engine initialEngine: Engine) {
        var engine = initialEngine
        print("Think v0.2.0 — Symbolic Logic Language")
        print("Type `:help` for syntax & commands, `:kb` to inspect state, `:quit` to exit.\n")

        var buffer = ""

        while true {
            let prompt = buffer.isEmpty ? "think> " : "  ...> "
            print(prompt, terminator: "")
            fflush(nil)

            guard let line = readLine(strippingNewline: true)
            else {
                print()
                break
            }
            let trimmed = line.trimmingCharacters(in: .whitespacesAndNewlines)

            if buffer.isEmpty {
                if trimmed.isEmpty || trimmed.hasPrefix("#") {
                    continue
                }
                if trimmed == ":q" || trimmed == ":quit" || trimmed == "quit" || trimmed == "exit" {
                    break
                }
                if trimmed == ":h" || trimmed == ":help" || trimmed == "help" {
                    print(helpText)
                    continue
                }
                if trimmed == ":kb" || trimmed == ":inspect" {
                    do {
                        let s = try engine.formatSummary()
                        print(s.isEmpty ? "(knowledge base is empty)" : s)
                    }
                    catch {
                        eprint(error.render(defaultSourceName: "<repl>", defaultSource: ""))
                    }
                    continue
                }
                if trimmed == ":json" {
                    do {
                        let val = try engine.kbToJSON()
                        print(val.toPrettyString())
                    }
                    catch {
                        eprint(error.render(defaultSourceName: "<repl>", defaultSource: ""))
                    }
                    continue
                }
                if trimmed == ":graph" || trimmed == ":mermaid" {
                    do {
                        print(try engine.formatMermaid())
                    }
                    catch {
                        eprint(error.render(defaultSourceName: "<repl>", defaultSource: ""))
                    }
                    continue
                }
                if trimmed == ":dot" {
                    do {
                        print(try engine.formatDot())
                    }
                    catch {
                        eprint(error.render(defaultSourceName: "<repl>", defaultSource: ""))
                    }
                    continue
                }
                if trimmed == ":reset" {
                    engine = Engine()
                    print("Knowledge base cleared.")
                    continue
                }
                if trimmed.hasPrefix(":load") {
                    let path = String(trimmed.dropFirst(":load".count))
                        .trimmingCharacters(in: .whitespacesAndNewlines)
                    if path.isEmpty {
                        eprintln("usage: :load <path/to/file.th>")
                        continue
                    }
                    let src: String
                    do {
                        src = try String(contentsOfFile: path, encoding: .utf8)
                    }
                    catch {
                        eprintln("error: could not read `\(path)`: \(error)")
                        continue
                    }
                    var snapshot = engine
                    snapshot.setCurrentFile(path)
                    do {
                        let stmts = try Parser.parse(src)
                        let outputs = try snapshot.executeProgram(stmts)
                        engine = snapshot
                        print("Loaded `\(path)`.")
                        for out in outputs {
                            print(out.formatHuman())
                        }
                    }
                    catch {
                        eprint(error.render(defaultSourceName: path, defaultSource: src))
                    }
                    continue
                }
            }

            buffer += line + "\n"
            if !delimitersBalanced(buffer) {
                continue
            }

            let source = buffer
            buffer = ""
            var snapshot = engine
            do {
                let stmts = try Parser.parse(source)
                let outputs = try snapshot.executeProgram(stmts)
                engine = snapshot
                for out in outputs {
                    print(out.formatHuman())
                }
            }
            catch {
                eprint(error.render(defaultSourceName: "<repl>", defaultSource: source))
            }
        }
    }

    private static func delimitersBalanced(_ src: String) -> Bool {
        var depth = 0
        var inQuotes = false
        var inComment = false
        var prevBackslash = false

        for sc in src.unicodeScalars {
            if inComment {
                if sc == "\n" { inComment = false }
                continue
            }
            if inQuotes {
                if sc == "\"" && !prevBackslash {
                    inQuotes = false
                }
                prevBackslash = (sc == "\\") && !prevBackslash
                continue
            }
            switch sc {
            case "#": inComment = true
            case "\"": inQuotes = true
            case "[", "{", "(": depth += 1
            case "]", "}", ")": depth -= 1
            default: break
            }
        }

        return depth <= 0
    }
}

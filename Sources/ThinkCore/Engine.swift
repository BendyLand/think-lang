import Foundation

#if canImport(Glibc)
    import Glibc
#elseif canImport(Musl)
    import Musl
#elseif canImport(Darwin)
    import Darwin
#endif

package struct OrderingGroup: Equatable, Sendable {
    var items: [String]
    var ranks: [String: Int]
}

package struct Constraint: Equatable, Sendable {
    var target: String
    var expr: Expr
    var span: Span
}

package struct ActionRuleDef: Equatable, Sendable {
    var params: [String]
    var body: Expr
    var span: Span
}

package struct ActionKey: Hashable, Comparable, Sendable {
    var name: String
    var arity: Int

    package static func < (lhs: ActionKey, rhs: ActionKey) -> Bool {
        if lhs.name != rhs.name {
            return lhs.name < rhs.name
        }
        return lhs.arity < rhs.arity
    }
}

package struct ActionCallSig: Hashable, Sendable {
    var name: String
    var args: [String]
}

public enum DefKind: UInt8, Equatable, Hashable, Sendable {
    case data = 0
    case variable = 1
    case set = 2
    case concept = 3
    case compose = 4
    case action = 5
}

public struct SymbolDef: Equatable, Sendable {
    public var name: String
    public var kind: DefKind
    public var file: String?
    public var span: Span
}

package struct ActiveSolve: Equatable, Sendable {
    var action: String
    var domainSet: Set<String>
    var codomainSet: Set<String>
    var distinctTarget: Bool
    var pureMapping: Bool
    var assigned: [String: String]
    var usedTargets: Set<String>
}

public struct Proof: Equatable, Sendable {
    public var summary: String
    public var result: Bool
    public var children: [Proof]

    public init(summary: String, result: Bool, children: [Proof] = []) {
        self.summary = summary
        self.result = result
        self.children = children
    }

    public func render() -> String {
        var out = "\(summary) => \(result ? "true" : "false")\n"
        for (idx, child) in children.enumerated() {
            let isLast = idx + 1 == children.count
            child.render(into: &out, prefix: "  ", isLast: isLast)
        }
        return out
    }

    private func render(into out: inout String, prefix: String, isLast: Bool) {
        let branch = isLast ? "└─ " : "├─ "
        out += "\(prefix)\(branch)\(summary) => \(result ? "true" : "false")\n"
        let nextPrefix = prefix + (isLast ? "   " : "│  ")
        for (idx, child) in children.enumerated() {
            let childLast = idx + 1 == children.count
            child.render(into: &out, prefix: nextPrefix, isLast: childLast)
        }
    }

    public func toJSON() -> JSONValue {
        .obj([
            ("summary", .string(summary)),
            ("result", .bool(result)),
            ("children", .array(children.map { $0.toJSON() })),
        ])
    }
}

public enum ExecOutput: Equatable, Sendable {
    case checkBool(exprStr: String, value: Bool)
    case checkBindings(exprStr: String, vars: [String], rows: [[String]])
    case explain(Proof)
    case assertPass(exprStr: String)
    case findResults(vars: [String], rows: [[String]])
    case possibleResults(target: String, combinations: [[String]])
    case givenResults(outputs: [ExecOutput])
    case solveResults(action: String, domain: String, codomain: String, pairs: [(String, String)]?)

    public static func == (lhs: ExecOutput, rhs: ExecOutput) -> Bool {
        switch (lhs, rhs) {
        case (.checkBool(let e1, let v1), .checkBool(let e2, let v2)):
            return e1 == e2 && v1 == v2
        case (.checkBindings(let e1, let v1, let r1), .checkBindings(let e2, let v2, let r2)):
            return e1 == e2 && v1 == v2 && r1 == r2
        case (.explain(let p1), .explain(let p2)):
            return p1 == p2
        case (.assertPass(let e1), .assertPass(let e2)):
            return e1 == e2
        case (.findResults(let v1, let r1), .findResults(let v2, let r2)):
            return v1 == v2 && r1 == r2
        case (.possibleResults(let t1, let c1), .possibleResults(let t2, let c2)):
            return t1 == t2 && c1 == c2
        case (.givenResults(let o1), .givenResults(let o2)):
            return o1 == o2
        case (
            .solveResults(let a1, let d1, let c1, let p1),
            .solveResults(let a2, let d2, let c2, let p2)
        ):
            guard a1 == a2 && d1 == d2 && c1 == c2 else { return false }
            switch (p1, p2) {
            case (nil, nil):
                return true
            case (.some(let l1), .some(let l2)):
                return l1.count == l2.count
                    && zip(l1, l2).allSatisfy { $0.0 == $1.0 && $0.1 == $1.1 }
            default:
                return false
            }
        default:
            return false
        }
    }

    public func formatHuman() -> String {
        switch self {
        case .checkBool(let exprStr, let value):
            let icon = value ? "✓" : "✗"
            return "\(icon) ? \(exprStr) => \(value)"

        case .checkBindings(let exprStr, let vars, let rows):
            if rows.isEmpty {
                return "✗ ? \(exprStr) => false (no matching bindings)"
            }
            var out =
                "✓ ? \(exprStr) => true (\(rows.count) match\(rows.count == 1 ? "" : "es")):\n"
            for row in rows {
                let pairs = zip(vars, row).map { "\($0) = \($1)" }.joined(separator: ", ")
                out += "    \(pairs)\n"
            }
            return out.trimmingTrailingWhitespace()

        case .explain(let proof):
            return "explain \(proof.render().trimmingTrailingWhitespace())"

        case .assertPass(let exprStr):
            return "✓ assert \(exprStr)"

        case .findResults(let vars, let rows):
            let header = vars.joined(separator: ", ")
            if rows.isEmpty {
                return "find \(header): (none)"
            }
            else if vars.count == 1 {
                let items = rows.map { $0[0] }.joined(separator: ", ")
                return "find \(header) (\(rows.count)): { \(items) }"
            }
            else {
                var out = "find \(header) (\(rows.count)):\n"
                for row in rows {
                    let pairs = zip(vars, row).map { "\($0) = \($1)" }.joined(separator: ", ")
                    out += "  \(pairs)\n"
                }
                return out.trimmingTrailingWhitespace()
            }

        case .possibleResults(let target, let combinations):
            if combinations.isEmpty {
                return "possible \(target): (none)"
            }
            var out = "possible \(target) (\(combinations.count)):\n"
            for combo in combinations {
                out += "  \(combo.joined(separator: " + "))\n"
            }
            return out.trimmingTrailingWhitespace()

        case .givenResults(let outputs):
            if outputs.isEmpty {
                return "given { ... }: ✓ consistent"
            }
            var out = "given {\n"
            for item in outputs {
                for line in splitLines(item.formatHuman()) {
                    out += "  \(line)\n"
                }
            }
            out.append("}")
            return out

        case .solveResults(let action, let domain, let codomain, let pairs):
            if let list = pairs {
                var out =
                    "✓ solve \(action): \(domain) -> \(codomain) (\(list.count) assignment\(list.count == 1 ? "" : "s")):\n"
                for (src, dst) in list {
                    out += "  \(src) -> \(dst)\n"
                }
                return out.trimmingTrailingWhitespace()
            }
            else {
                return "✗ solve \(action): \(domain) -> \(codomain) => unsatisfiable"
            }
        }
    }

    public func toJSON() -> JSONValue {
        switch self {
        case .checkBool(let exprStr, let value):
            return .obj([
                ("type", .string("check")),
                ("expr", .string(exprStr)),
                ("value", .bool(value)),
            ])

        case .checkBindings(let exprStr, let vars, let rows):
            let bindings: [JSONValue] = rows.map { row in
                .object(zip(vars, row).map { JSONEntry($0, .string($1)) })
            }
            return .obj([
                ("type", .string("check_bindings")),
                ("expr", .string(exprStr)),
                ("value", .bool(!rows.isEmpty)),
                ("bindings", .array(bindings)),
            ])

        case .explain(let proof):
            return .obj([
                ("type", .string("explain")),
                ("proof", proof.toJSON()),
            ])

        case .assertPass(let exprStr):
            return .obj([
                ("type", .string("assert")),
                ("expr", .string(exprStr)),
                ("passed", .bool(true)),
            ])

        case .findResults(let vars, let rows):
            let matches: [JSONValue] = rows.map { row in
                .object(zip(vars, row).map { JSONEntry($0, .string($1)) })
            }
            return .obj([
                ("type", .string("find")),
                ("vars", .array(vars.map { .string($0) })),
                ("matches", .array(matches)),
            ])

        case .possibleResults(let target, let combinations):
            return .obj([
                ("type", .string("possible")),
                ("target", .string(target)),
                ("combinations", .array(combinations.map { .array($0.map { .string($0) }) })),
            ])

        case .givenResults(let outputs):
            return .obj([
                ("type", .string("given")),
                ("outputs", .array(outputs.map { $0.toJSON() })),
            ])

        case .solveResults(let action, let domain, let codomain, let pairs):
            let assignments: JSONValue
            if let list = pairs {
                assignments = .object(list.map { JSONEntry($0.0, .string($0.1)) })
            }
            else {
                assignments = .null
            }
            return .obj([
                ("type", .string("solve")),
                ("action", .string(action)),
                ("domain", .string(domain)),
                ("codomain", .string(codomain)),
                ("satisfiable", .bool(pairs != nil)),
                ("assignments", assignments),
            ])
        }
    }
}

/// Symbolic logic inference engine with value-type Copy-on-Write semantics.
/// Hypothetical `given { ... }` / `contradicts { ... }` forks copy `self` in O(1)
/// and mutate isolated branches without affecting global Knowledge Base state.
public struct Engine: Sendable {
    package var entities: [String] = []
    package var entitySet: Set<String> = []
    package var rawData: Set<String> = []
    package var variables: [String] = []
    package var variableSet: Set<String> = []
    package var directParents: [String: [String]] = [:]
    package var components: [String: [String]] = [:]
    package var namedSets: [String: [String]] = [:]
    package var setDefs: [(name: String, expr: SetExpr)] = []
    package var orderings: [OrderingGroup] = []
    package var composeRules: [String: (parts: [ComposePart], span: Span)] = [:]
    package var constraints: [Constraint] = []
    package var derivedConcepts: [String: (expr: Expr, span: Span)] = [:]
    package var actionFacts: [ActionKey: [[String]]] = [:]
    package var actionRules: [ActionKey: [ActionRuleDef]] = [:]
    package var actionTraits: [String: Set<RelTrait>] = [:]

    // File Import & Editor Metadata
    package var currentFile: String?
    package var baseDir: String?
    package var loadedFiles: Set<String> = []
    package var importStack: [String] = []
    public private(set) var symbolDefs: [String: SymbolDef] = [:]
    public private(set) var docSymbols: [SymbolDef] = []

    // Materialized / Derived Caches
    package var dirty: Bool = false
    package var lineage: [String: Set<String>] = [:]
    package var actionCache: [ActionKey: Set<[String]>] = [:]
    package var activeSolve: ActiveSolve?

    public init() {}

    public mutating func setCurrentFile(_ path: String) {
        if let parent = parentDirectory(of: path), !parent.isEmpty {
            baseDir = parent
        }
        if let canon = canonicalizePath(path) {
            loadedFiles.insert(canon)
            importStack = [canon]
            currentFile = canon
        }
        else {
            importStack.removeAll()
            currentFile = path
        }
    }

    public mutating func setBaseDir(_ dir: String) {
        baseDir = dir
    }

    private mutating func recordDef(
        name: String,
        span: Span,
        kind: DefKind,
        overwriteKind: Bool
    ) {
        let def = SymbolDef(name: name, kind: kind, file: currentFile, span: span)
        if importStack.count <= 1 {
            docSymbols.append(def)
        }
        if overwriteKind || symbolDefs[name] == nil {
            symbolDefs[name] = def
        }
    }

    public mutating func executeProgram(_ stmts: [Stmt]) throws(Diagnostic) -> [ExecOutput] {
        var outputs: [ExecOutput] = []
        for stmt in stmts {
            outputs.append(contentsOf: try executeStmtMulti(stmt))
        }
        try ensureMaterialized()
        return outputs
    }

    @discardableResult
    public mutating func executeStmt(_ stmt: Stmt) throws(Diagnostic) -> ExecOutput? {
        var outs = try executeStmtMulti(stmt)
        return outs.popLast()
    }

    private mutating func executeStmtMulti(_ stmt: Stmt) throws(Diagnostic) -> [ExecOutput] {
        switch stmt {
        case .use(let path, let span):
            return try executeUse(rawPath: path, span: span)

        case .dataDecl(let name, let span):
            registerEntity(name)
            rawData.insert(name)
            recordDef(name: name, span: span, kind: .data, overwriteKind: false)
            dirty = true
            return []

        case .fact(let name, let rhs, let span):
            applyFact(name: name, rhs: rhs)
            recordDef(name: name, span: span, kind: .variable, overwriteKind: false)
            dirty = true
            return []

        case .without(let target, let span):
            try applyRetraction(target, span: span)
            dirty = true
            return []

        case .orderedGroup(let items, let sharedRHS, _):
            var ranks: [String: Int] = [:]
            var groupNames: [String] = []
            for (idx, item) in items.enumerated() {
                if ranks[item.name] != nil {
                    throw Diagnostic(
                        message: "duplicate item `\(item.name)` in ordered `[ ... ]` group",
                        span: item.span
                    )
                }
                registerVariable(item.name)
                recordDef(name: item.name, span: item.span, kind: .variable, overwriteKind: false)
                if let rhs = item.rhs {
                    applyFact(name: item.name, rhs: rhs)
                }
                if let shared = sharedRHS {
                    applyFact(name: item.name, rhs: shared)
                }
                ranks[item.name] = idx
                groupNames.append(item.name)
            }
            orderings.append(OrderingGroup(items: groupNames, ranks: ranks))
            dirty = true
            return []

        case .setGroup(let items, let sharedRHS, _):
            for item in items {
                registerVariable(item.name)
                recordDef(name: item.name, span: item.span, kind: .variable, overwriteKind: false)
                if let rhs = item.rhs {
                    applyFact(name: item.name, rhs: rhs)
                }
                if let shared = sharedRHS {
                    applyFact(name: item.name, rhs: shared)
                }
            }
            dirty = true
            return []

        case .namedSet(let name, let expr, let span):
            try registerAndValidateSetExpr(expr)
            recordDef(name: name, span: span, kind: .set, overwriteKind: true)
            namedSets[name] = evalSetExpr(expr)
            if let existingIdx = setDefs.firstIndex(where: { $0.name == name }) {
                setDefs[existingIdx].expr = expr
            }
            else {
                setDefs.append((name: name, expr: expr))
            }
            dirty = true
            return []

        case .composeRule(let name, let parts, let span):
            for p in parts {
                if !isKnownSymbol(p.label) {
                    throw unknownSymbolError(p.label, span: span)
                }
            }
            registerEntity(name)
            recordDef(name: name, span: span, kind: .compose, overwriteKind: true)
            composeRules[name] = (parts: parts, span: span)
            dirty = true
            return []

        case .conceptRule(let name, let expr, let span):
            try validateExprSymbols(expr, bound: [], allowImplicitSubject: true)
            if entitySet.contains(name) || namedSets[name] != nil {
                constraints.append(Constraint(target: name, expr: expr, span: span))
            }
            else {
                recordDef(name: name, span: span, kind: .concept, overwriteKind: true)
                derivedConcepts[name] = (expr: expr, span: span)
            }
            dirty = true
            return []

        case .queryAssign(let name, let query, let span):
            if query.vars.count != 1 {
                throw Diagnostic(
                    message:
                        "cannot assign multi-variable `find` query to set `\(name)` (expected 1 query variable, found \(query.vars.count))",
                    span: span
                )
            }
            try ensureMaterialized()
            let rows = try solveFind(query)
            let members = rows.map { $0[0] }
            setDefs.removeAll(where: { $0.name == name })
            namedSets[name] = members
            recordDef(name: name, span: span, kind: .set, overwriteKind: true)
            dirty = true
            return []

        case .actionFact(let name, let argSets, let span):
            let arity = argSets.count
            if actionTraits[name] != nil && arity != 2 {
                throw Diagnostic(
                    message:
                        "action `\(name)` has relational traits (`symmetric`/`transitive`) and must take 2 arguments, found \(arity)",
                    span: span
                )
            }
            recordDef(name: name, span: span, kind: .action, overwriteKind: false)
            let tuples = cartesianProduct(argSets)
            for tup in tuples {
                for item in tup {
                    registerVariable(item)
                }
            }
            let key = ActionKey(name: name, arity: arity)
            var list = actionFacts[key, default: []]
            for tup in tuples where !list.contains(tup) {
                list.append(tup)
            }
            actionFacts[key] = list
            dirty = true
            return []

        case .actionRule(let name, let params, let body, let span):
            if actionTraits[name] != nil && params.count != 2 {
                throw Diagnostic(
                    message:
                        "action `\(name)` has relational traits (`symmetric`/`transitive`) and must take 2 arguments, found \(params.count)",
                    span: span
                )
            }
            var bound: Set<String> = []
            for p in params {
                if !bound.insert(p).inserted {
                    throw Diagnostic(
                        message: "duplicate parameter `\(p)` in action rule `\(name)`",
                        span: span
                    )
                }
            }
            recordDef(name: name, span: span, kind: .action, overwriteKind: true)
            let key = ActionKey(name: name, arity: params.count)
            let hadPriorKey = actionRules[key] != nil
            if !hadPriorKey {
                actionRules[key] = []
            }
            do {
                try validateExprSymbols(body, bound: bound, allowImplicitSubject: false)
            }
            catch {
                if !hadPriorKey && (actionRules[key]?.isEmpty ?? true) {
                    actionRules.removeValue(forKey: key)
                }
                throw error
            }
            actionRules[key, default: []].append(
                ActionRuleDef(params: params, body: body, span: span)
            )
            dirty = true
            return []

        case .traitDecl(let kind, let targets, let span):
            for t in targets {
                let badArity =
                    (Array(actionFacts.keys) + Array(actionRules.keys))
                    .first(where: { $0.name == t && $0.arity != 2 })?
                    .arity
                if let a = badArity {
                    throw Diagnostic(
                        message:
                            "`\(kind)` trait requires a binary (2-argument) action, but `\(t)` has arity \(a)",
                        span: span
                    )
                }
                actionTraits[t, default: []].insert(kind)
                let key = ActionKey(name: t, arity: 2)
                if actionFacts[key] == nil {
                    actionFacts[key] = []
                }
                recordDef(name: t, span: span, kind: .action, overwriteKind: false)
            }
            dirty = true
            return []

        case .given(let body, _):
            var fork = self
            let subOutputs = try fork.executeProgram(body)
            return [.givenResults(outputs: subOutputs)]

        case .solve(let query):
            return [try solveRelation(query)]

        case .check(let expr, _):
            try ensureMaterialized()
            let freeVars = try collectFreeQueryVars(expr)
            if freeVars.isEmpty {
                let val = try evalClosed(expr, env: [:], subject: nil)
                return [.checkBool(exprStr: expr.description, value: val)]
            }
            else {
                let q = FindQuery(
                    vars: freeVars.map { VarSpec(name: $0, domain: nil) },
                    condition: expr,
                    span: expr.span
                )
                let rows = try solveFind(q)
                return [
                    .checkBindings(exprStr: expr.description, vars: freeVars, rows: rows)
                ]
            }

        case .explain(let expr, _):
            try ensureMaterialized()
            try validateExprSymbols(expr, bound: [], allowImplicitSubject: false)
            let free = try collectFreeQueryVars(expr)
            if let firstUnbound = free.first {
                throw Diagnostic(
                    message:
                        "`explain` requires concrete entities, found unbound variable `\(firstUnbound)`",
                    span: expr.span
                ).withHint(
                    "use `find` to search for unknown variables, then `explain` a specific result"
                )
            }
            var visited: Set<ActionCallSig> = []
            let proof = try explainExprRec(expr, env: [:], subject: nil, visitedActions: &visited)
            return [.explain(proof)]

        case .assert(let expr, let span):
            try ensureMaterialized()
            let free = try collectFreeQueryVars(expr)
            if let firstUnbound = free.first {
                throw Diagnostic(
                    message:
                        "`assert` requires a closed logical expression, found unbound variable `\(firstUnbound)`",
                    span: span
                )
            }
            let val = try evalClosed(expr, env: [:], subject: nil)
            if !val {
                var visited: Set<ActionCallSig> = []
                let proof = try explainExprRec(
                    expr,
                    env: [:],
                    subject: nil,
                    visitedActions: &visited
                )
                let formattedProof = proof
                    .render()
                    .trimmingCharacters(in: .whitespacesAndNewlines)
                    .replacingOccurrences(of: "\n", with: "\n           ")
                throw Diagnostic(
                    message: "assertion failed: `\(expr)` evaluated to false",
                    span: span
                ).withHint(formattedProof)
            }
            return [.assertPass(exprStr: expr.description)]

        case .find(let query):
            try ensureMaterialized()
            let rows = try solveFind(query)
            return [.findResults(vars: query.vars.map(\.name), rows: rows)]

        case .possible(let target, let span):
            try ensureMaterialized()
            guard let (parts, _) = composeRules[target] else {
                throw Diagnostic(
                    message:
                        "`\(target)` does not have a `+` composition rule (e.g. `\(target) = a + b`)",
                    span: span
                )
            }
            let combinations = generatePossibleCombinations(parts)
            return [.possibleResults(target: target, combinations: combinations)]
        }
    }

    // MARK: - File Import (`use`)

    private mutating func executeUse(
        rawPath: String,
        span: Span
    ) throws(Diagnostic) -> [ExecOutput] {
        let base =
            currentFile.flatMap { parentDirectory(of: $0) }
            ?? baseDir
            ?? "."
        let candidate = joinPath(base, rawPath)

        guard let canon = canonicalizePath(candidate)
        else {
            let reason = String(cString: strerror(errno))
            throw Diagnostic(
                message: "could not read imported file `\(rawPath)`: \(reason)",
                span: span
            )
        }

        if importStack.contains(canon) {
            throw Diagnostic(
                message: "circular `use` import detected for `\(rawPath)`",
                span: span
            )
        }

        if loadedFiles.contains(canon) {
            return []
        }

        let src: String
        do {
            src = try String(contentsOfFile: canon, encoding: .utf8)
        }
        catch {
            throw Diagnostic(
                message: "could not read imported file `\(rawPath)`: \(error)",
                span: span
            )
        }

        let stmts: [Stmt]
        do {
            stmts = try Parser.parse(src)
        }
        catch {
            throw error.withSourceIfUnset(name: candidate, source: src)
        }

        let prevFile = currentFile
        currentFile = canon
        loadedFiles.insert(canon)
        importStack.append(canon)

        defer {
            _ = importStack.popLast()
            currentFile = prevFile
        }

        do {
            _ = try executeProgram(stmts)
        }
        catch {
            throw error.withSourceIfUnset(name: candidate, source: src)
        }

        return []
    }

    // MARK: - Registration, Retraction & Set Algebra Helpers

    private mutating func registerEntity(_ name: String) {
        if entitySet.insert(name).inserted {
            entities.append(name)
        }
    }

    private mutating func registerVariable(_ name: String) {
        registerEntity(name)
        if variableSet.insert(name).inserted {
            variables.append(name)
        }
    }

    private mutating func applyFact(name: String, rhs: FactRHS) {
        registerVariable(name)
        switch rhs {
        case .single(let parent):
            registerEntity(parent)
            var list = directParents[name, default: []]
            if !list.contains(parent) {
                list.append(parent)
            }
            directParents[name] = list

        case .labels(let labels):
            var list = directParents[name, default: []]
            for label in labels {
                registerEntity(label)
                if !list.contains(label) {
                    list.append(label)
                }
            }
            directParents[name] = list

        case .composite(let parts):
            for p in parts {
                registerVariable(p)
            }
            components[name] = parts
        }
    }

    private mutating func applyRetraction(_ target: RetractTarget, span: Span) throws(Diagnostic) {
        switch target {
        case .fact(let name, let rhs):
            guard isKnownSymbol(name)
            else {
                throw unknownSymbolError(name, span: span)
            }
            switch rhs {
            case .single(let parent):
                guard isKnownSymbol(parent)
                else {
                    throw unknownSymbolError(parent, span: span)
                }
                directParents[name]?.removeAll(where: { $0 == parent })

            case .labels(let labels):
                for label in labels where !isKnownSymbol(label) {
                    throw unknownSymbolError(label, span: span)
                }
                let drop = Set(labels)
                directParents[name]?.removeAll(where: { drop.contains($0) })

            case .composite(let parts):
                for p in parts where !isKnownSymbol(p) {
                    throw unknownSymbolError(p, span: span)
                }
                if components[name] == parts {
                    components.removeValue(forKey: name)
                }
            }

        case .actionFact(let name, let argSets):
            let key = ActionKey(name: name, arity: argSets.count)
            if actionFacts[key] == nil && actionRules[key] == nil {
                throw Diagnostic(message: "unknown action `\(name)`", span: span)
            }
            let tuples = cartesianProduct(argSets)
            for tup in tuples {
                for item in tup where !isKnownSymbol(item) {
                    throw unknownSymbolError(item, span: span)
                }
            }
            let drop = Set(tuples)
            actionFacts[key]?.removeAll(where: { drop.contains($0) })
        }
    }

    private mutating func registerAndValidateSetExpr(_ expr: SetExpr) throws(Diagnostic) {
        switch expr {
        case .literal(let members, _):
            for m in members {
                registerVariable(m)
            }
        case .ref(let sym, let span):
            if !isKnownSymbol(sym) {
                throw unknownSymbolError(sym, span: span)
            }
        case .binary(_, let left, let right, _):
            try registerAndValidateSetExpr(left)
            try registerAndValidateSetExpr(right)
        }
    }

    package func evalSetExpr(_ expr: SetExpr) -> [String] {
        switch expr {
        case .literal(let members, _):
            var seen: Set<String> = []
            var out: [String] = []
            out.reserveCapacity(members.count)
            for m in members where seen.insert(m).inserted {
                out.append(m)
            }
            return out

        case .ref(let sym, _):
            return domain(for: sym)

        case .binary(let op, let left, let right, _):
            let l = evalSetExpr(left)
            let r = evalSetExpr(right)
            switch op {
            case .union:
                var seen = Set(l)
                var out = l
                for item in r where seen.insert(item).inserted {
                    out.append(item)
                }
                return out
            case .intersect:
                let rSet = Set(r)
                return l.filter { rSet.contains($0) }
            case .diff:
                let rSet = Set(r)
                return l.filter { !rSet.contains($0) }
            }
        }
    }

    package func isKnownSymbol(_ sym: String) -> Bool {
        entitySet.contains(sym)
            || namedSets[sym] != nil
            || derivedConcepts[sym] != nil
            || composeRules[sym] != nil
    }

    package func isLogicVarCandidate(_ sym: String) -> Bool {
        guard !isKnownSymbol(sym)
        else { return false }
        if sym == "_" { return true }
        guard let first = sym.unicodeScalars.first
        else { return false }
        return first.value >= 65 && first.value <= 90
    }

    package func unknownSymbolError(_ sym: String, span: Span) -> Diagnostic {
        let all = Set(entities).union(namedSets.keys).union(derivedConcepts.keys)
        let candidates = all.sorted()

        var best: (dist: Int, name: String)?
        for cand in candidates {
            let d = editDistance(sym, cand)
            if d <= 3 {
                if let cur = best {
                    if d < cur.dist {
                        best = (d, cand)
                    }
                }
                else {
                    best = (d, cand)
                }
            }
        }

        let diag = Diagnostic(message: "unknown data or variable `\(sym)`", span: span)
        if let (_, suggestion) = best {
            return diag.withHint("did you mean `\(suggestion)`?")
        }
        return diag.withHint(
            "declare raw data first, or start unbound logic variables with an uppercase letter"
        )
    }

    private func validateTerm(
        _ term: String,
        bound: Set<String>,
        span: Span
    ) throws(Diagnostic) {
        if bound.contains(term) || isKnownSymbol(term) || isLogicVarCandidate(term) {
            return
        }
        throw unknownSymbolError(term, span: span)
    }

    private func validateExprSymbols(
        _ expr: Expr,
        bound: Set<String>,
        allowImplicitSubject: Bool
    ) throws(Diagnostic) {
        switch expr {
        case .ident(let name, let span):
            if !allowImplicitSubject {
                throw Diagnostic(
                    message:
                        "bare identifier `\(name)` cannot be used as a standalone condition here",
                    span: span
                ).withHint(
                    "compare it against a variable (e.g. `A == \(name)`) or invoke an action"
                )
            }
            if !isKnownSymbol(name) {
                throw unknownSymbolError(name, span: span)
            }

        case .subjectOrder(_, let right, let span):
            if !allowImplicitSubject {
                throw Diagnostic(
                    message:
                        "implicit ordering expression requires a concept definition (`name = > target`)",
                    span: span
                )
            }
            if !isKnownSymbol(right) {
                throw unknownSymbolError(right, span: span)
            }

        case .not(let inner, _):
            try validateExprSymbols(
                inner,
                bound: bound,
                allowImplicitSubject: allowImplicitSubject
            )

        case .binary(_, let left, let right, _):
            try validateExprSymbols(left, bound: bound, allowImplicitSubject: allowImplicitSubject)
            try validateExprSymbols(right, bound: bound, allowImplicitSubject: allowImplicitSubject)

        case .compare(_, let left, let right, let span):
            try validateTerm(left, bound: bound, span: span)
            try validateTerm(right, bound: bound, span: span)

        case .distinct(let args, let span):
            for a in args {
                try validateTerm(a, bound: bound, span: span)
            }

        case .actionCall(let name, let args, let span):
            let key = ActionKey(name: name, arity: args.count)
            let exists =
                actionFacts[key] != nil
                || actionRules[key] != nil
                || (activeSolve?.action == name && args.count == 2)
            if !exists {
                let otherArity =
                    (Array(actionFacts.keys) + Array(actionRules.keys))
                    .first(where: { $0.name == name })?
                    .arity
                if let expectedArity = otherArity {
                    throw Diagnostic(
                        message:
                            "action `\(name)` expects \(expectedArity) argument(s), found \(args.count)",
                        span: span
                    )
                }
                throw Diagnostic(message: "unknown action `\(name)`", span: span)
            }
            for a in args {
                try validateTerm(a, bound: bound, span: span)
            }

        case .quantifier(_, let variable, let domain, let body, let span):
            if let d = domain, !isKnownSymbol(d) {
                throw unknownSymbolError(d, span: span)
            }
            var nextBound = bound
            nextBound.insert(variable)
            try validateExprSymbols(
                body,
                bound: nextBound,
                allowImplicitSubject: allowImplicitSubject
            )

        case .contradicts:
            break
        }
    }

    private func collectFreeQueryVars(_ expr: Expr) throws(Diagnostic) -> [String] {
        var bound: Set<String> = []
        try validateExprSymbols(expr, bound: bound, allowImplicitSubject: false)
        var free: [String] = []
        var seen: Set<String> = []
        collectVarsRec(expr, bound: &bound, free: &free, seen: &seen)
        return free
    }

    private func collectVarsRec(
        _ expr: Expr,
        bound: inout Set<String>,
        free: inout [String],
        seen: inout Set<String>
    ) {
        func maybePush(_ sym: String, bound: Set<String>) {
            if !bound.contains(sym) && isLogicVarCandidate(sym) && sym != "_" {
                if seen.insert(sym).inserted {
                    free.append(sym)
                }
            }
        }

        switch expr {
        case .ident, .subjectOrder:
            break
        case .not(let inner, _):
            collectVarsRec(inner, bound: &bound, free: &free, seen: &seen)
        case .binary(_, let left, let right, _):
            collectVarsRec(left, bound: &bound, free: &free, seen: &seen)
            collectVarsRec(right, bound: &bound, free: &free, seen: &seen)
        case .compare(_, let left, let right, _):
            maybePush(left, bound: bound)
            maybePush(right, bound: bound)
        case .distinct(let args, _), .actionCall(_, let args, _):
            for a in args {
                maybePush(a, bound: bound)
            }
        case .quantifier(_, let variable, _, let body, _):
            let inserted = bound.insert(variable).inserted
            collectVarsRec(body, bound: &bound, free: &free, seen: &seen)
            if inserted {
                bound.remove(variable)
            }
        case .contradicts(let stmts, _):
            for s in stmts {
                collectStmtSlotVars(s, bound: bound, free: &free, seen: &seen)
            }
        }
    }

    private func collectStmtSlotVars(
        _ stmt: Stmt,
        bound: Set<String>,
        free: inout [String],
        seen: inout Set<String>
    ) {
        func maybePush(_ sym: String) {
            if !bound.contains(sym) && isLogicVarCandidate(sym) && sym != "_" {
                if seen.insert(sym).inserted {
                    free.append(sym)
                }
            }
        }

        switch stmt {
        case .fact(let name, let rhs, _):
            maybePush(name)
            switch rhs {
            case .single(let p): maybePush(p)
            case .composite(let ps), .labels(let ps):
                for p in ps { maybePush(p) }
            }

        case .actionFact(_, let argSets, _):
            for slot in argSets {
                for item in slot { maybePush(item) }
            }

        case .without(let target, _):
            switch target {
            case .fact(let name, let rhs):
                maybePush(name)
                switch rhs {
                case .single(let p): maybePush(p)
                case .composite(let ps), .labels(let ps):
                    for p in ps { maybePush(p) }
                }
            case .actionFact(_, let argSets):
                for slot in argSets {
                    for item in slot { maybePush(item) }
                }
            }

        default:
            break
        }
    }

    private func substituteStmt(_ stmt: Stmt, env: [String: String]) -> Stmt {
        if env.isEmpty { return stmt }
        func sub(_ s: String) -> String { resolve(s, env: env) }
        func subRHS(_ rhs: FactRHS) -> FactRHS {
            switch rhs {
            case .single(let p): .single(sub(p))
            case .composite(let ps): .composite(ps.map(sub))
            case .labels(let ps): .labels(ps.map(sub))
            }
        }
        switch stmt {
        case .fact(let name, let rhs, let span):
            return .fact(name: sub(name), rhs: subRHS(rhs), span: span)
        case .actionFact(let name, let argSets, let span):
            return .actionFact(
                name: name,
                argSets: argSets.map { $0.map(sub) },
                span: span
            )
        case .without(let target, let span):
            let nextTarget: RetractTarget =
                switch target {
                case .fact(let name, let rhs):
                    .fact(name: sub(name), rhs: subRHS(rhs))
                case .actionFact(let name, let argSets):
                    .actionFact(name: name, argSets: argSets.map { $0.map(sub) })
                }
            return .without(target: nextTarget, span: span)
        default:
            return stmt
        }
    }

    // MARK: - Fixpoint Materialization & Constraint Checking

    public mutating func ensureMaterialized() throws(Diagnostic) {
        if !dirty { return }

        // 1. Initialize lineage: every entity starts with itself
        lineage.removeAll(keepingCapacity: true)
        for e in entities {
            lineage[e] = [e]
        }

        // 2. Initialize actionCache with ground actionFacts
        actionCache.removeAll(keepingCapacity: true)
        for (key, tuples) in actionFacts {
            actionCache[key] = Set(tuples)
        }
        for key in actionRules.keys where actionCache[key] == nil {
            actionCache[key] = []
        }
        for tName in actionTraits.keys {
            let key = ActionKey(name: tName, arity: 2)
            if actionCache[key] == nil {
                actionCache[key] = []
            }
        }

        // 3. Joint Fixpoint Loop
        let universe = domainEntities()
        let allEnts = entities
        let composeKeys = composeRules.map { (name: $0.key, parts: $0.value.parts) }
        let conceptKeys = derivedConcepts.map { (name: $0.key, expr: $0.value.expr) }
        let currentSetDefs = setDefs
        let actionKeys = actionRules.map { (key: $0.key, rules: $0.value) }
        let traitKeys = actionTraits.map { (name: $0.key, traits: $0.value) }

        let maxIters = 128
        for _ in 0..<maxIters {
            var changed = false

            // 3a. Direct `<-` and derived concept transitive closure
            for e in allEnts {
                let currentLabels = Array(lineage[e] ?? [])
                var additions: [String] = []
                for lbl in currentLabels {
                    if let parents = directParents[lbl] {
                        additions.append(contentsOf: parents)
                    }
                    if let lblLin = lineage[lbl] {
                        additions.append(contentsOf: lblLin)
                    }
                }
                var entry = lineage[e, default: []]
                for a in additions {
                    if entry.insert(a).inserted {
                        changed = true
                    }
                }
                lineage[e] = entry
            }

            // 3b. Composition rules (`child = parent + distinct parent`)
            for (ruleName, parts) in composeKeys {
                for e in allEnts {
                    if let comps = components[e], matchesComposition(comps: comps, parts: parts) {
                        if lineage[e, default: []].insert(ruleName).inserted {
                            changed = true
                        }
                    }
                }
            }

            // 3c. Derived unary concepts (`leadership = manager or upper-manager`)
            for (conceptName, expr) in conceptKeys {
                for e in allEnts {
                    let holds = try evalClosed(expr, env: [:], subject: e)
                    if holds {
                        if lineage[e, default: []].insert(conceptName).inserted {
                            changed = true
                        }
                    }
                    else if lineage[e]?.remove(conceptName) != nil {
                        changed = true
                    }
                }
            }

            // 3d. Set algebra expressions (`reviewers = leadership | legal`)
            for (setName, setExpr) in currentSetDefs {
                let nextMembers = evalSetExpr(setExpr)
                if namedSets[setName] != nextMembers {
                    namedSets[setName] = nextMembers
                    changed = true
                }
            }

            // 3e. Action rules & relational traits (`symmetric`, `transitive`) stratified fixpoint
            if !universe.isEmpty && (!actionKeys.isEmpty || !traitKeys.isEmpty) {
                var nextActions: [ActionKey: Set<[String]>] = [:]
                for (key, tuples) in actionFacts {
                    nextActions[key] = Set(tuples)
                }
                for (key, rules) in actionKeys {
                    var updatedSet = nextActions[key, default: []]
                    if saturatingPow(universe.count, key.arity) <= 25_000 {
                        for tup in powerTuples(domain: universe, arity: key.arity) {
                            if updatedSet.contains(tup) { continue }
                            for rule in rules {
                                var env: [String: String] = [:]
                                env.reserveCapacity(key.arity)
                                for (p, val) in zip(rule.params, tup) {
                                    env[p] = val
                                }
                                if try evalClosed(rule.body, env: env, subject: nil) {
                                    updatedSet.insert(tup)
                                    break
                                }
                            }
                        }
                    }
                    nextActions[key] = updatedSet
                }

                // Apply `symmetric` and `transitive` closures on binary relations
                for (tName, traits) in traitKeys {
                    let key = ActionKey(name: tName, arity: 2)
                    var set = nextActions[key, default: []]
                    let isSym = traits.contains(.symmetric)
                    let isTrans = traits.contains(.transitive)
                    while true {
                        let prevCount = set.count
                        if isSym {
                            let rev = set.filter { $0.count == 2 }.map { [$0[1], $0[0]] }
                            set.formUnion(rev)
                        }
                        if isTrans {
                            var adj: [String: [String]] = [:]
                            for t in set where t.count == 2 {
                                adj[t[0], default: []].append(t[1])
                            }
                            let snapshot = Array(set)
                            for t in snapshot where t.count == 2 {
                                if let nexts = adj[t[1]] {
                                    for c in nexts {
                                        set.insert([t[0], c])
                                    }
                                }
                            }
                        }
                        if set.count == prevCount { break }
                    }
                    nextActions[key] = set
                }

                if nextActions != actionCache {
                    actionCache = nextActions
                    changed = true
                }
            }

            if !changed { break }
        }

        // 4. Verify all invariants & composition constraints
        try verifyConstraints()
        dirty = false
    }

    private func verifyConstraints() throws(Diagnostic) {
        for c in constraints {
            for e in entities {
                if entityMatches(subject: e, target: c.target) {
                    let ok = try evalClosed(c.expr, env: [:], subject: e)
                    if !ok {
                        throw Diagnostic.contradiction(
                            "logical contradiction: `\(e)` is `\(c.target)`, which violates rule `\(c.target) = \(c.expr)`",
                            span: c.span
                        )
                    }
                }
            }
        }

        for (ruleName, (parts, span)) in composeRules {
            for (ent, comps) in components {
                let explicitlyLabeled = directParents[ent]?.contains(ruleName) ?? false
                if explicitlyLabeled && !matchesComposition(comps: comps, parts: parts) {
                    let ruleDesc = parts.map { $0.distinct ? "distinct \($0.label)" : $0.label }
                    throw Diagnostic.contradiction(
                        "logical contradiction: `\(ent)` (`\(comps.joined(separator: " + "))`) violates composition rule `\(ruleName) = \(ruleDesc.joined(separator: " + "))`",
                        span: span
                    )
                }
            }
        }
    }

    private func matchesComposition(comps: [String], parts: [ComposePart]) -> Bool {
        if comps.count != parts.count { return false }
        var used = Array(repeating: false, count: comps.count)
        var chosen: [String] = []
        chosen.reserveCapacity(parts.count)
        return matchCompRec(comps: comps, parts: parts, idx: 0, used: &used, chosen: &chosen)
    }

    private func matchCompRec(
        comps: [String],
        parts: [ComposePart],
        idx: Int,
        used: inout [Bool],
        chosen: inout [String]
    ) -> Bool {
        if idx == parts.count {
            for (i, part) in parts.enumerated() where part.distinct {
                for (j, other) in chosen.enumerated() where i != j && chosen[i] == other {
                    return false
                }
            }
            return true
        }

        for cIdx in 0..<comps.count where !used[cIdx] {
            let cand = comps[cIdx]
            if entityMatches(subject: cand, target: parts[idx].label) {
                used[cIdx] = true
                chosen.append(cand)
                if matchCompRec(
                    comps: comps,
                    parts: parts,
                    idx: idx + 1,
                    used: &used,
                    chosen: &chosen
                ) {
                    return true
                }
                _ = chosen.popLast()
                used[cIdx] = false
            }
        }
        return false
    }

    private func generatePossibleCombinations(_ parts: [ComposePart]) -> [[String]] {
        let nonLeaf = Set(directParents.values.joined())
        let domain = domainEntities().filter { !nonLeaf.contains($0) }
        var results: [[String]] = []
        var seenCanonical: Set<[String]> = []
        var current: [String] = []
        current.reserveCapacity(parts.count)
        genCombosRec(
            domain: domain,
            parts: parts,
            idx: 0,
            current: &current,
            seenCanonical: &seenCanonical,
            results: &results
        )
        return results
    }

    private func genCombosRec(
        domain: [String],
        parts: [ComposePart],
        idx: Int,
        current: inout [String],
        seenCanonical: inout Set<[String]>,
        results: inout [[String]]
    ) {
        if idx == parts.count {
            for (i, part) in parts.enumerated() where part.distinct {
                for (j, other) in current.enumerated() where i != j && current[i] == other {
                    return
                }
            }
            let canonical = current.sorted()
            if seenCanonical.insert(canonical).inserted {
                results.append(current)
            }
            return
        }

        for cand in domain {
            if entityMatches(subject: cand, target: parts[idx].label) {
                current.append(cand)
                genCombosRec(
                    domain: domain,
                    parts: parts,
                    idx: idx + 1,
                    current: &current,
                    seenCanonical: &seenCanonical,
                    results: &results
                )
                _ = current.popLast()
            }
        }
    }

    // MARK: - Core Semantic Predicates

    public func domainEntities() -> [String] {
        !variables.isEmpty ? variables : entities
    }

    public func domain(for domainOpt: String?) -> [String] {
        guard let dom = domainOpt
        else {
            return domainEntities()
        }
        if let members = namedSets[dom] {
            return members
        }
        return domainEntities().filter { entityMatches(subject: $0, target: dom) }
    }

    public func entityMatches(subject: String, target: String) -> Bool {
        if subject == target { return true }
        if let members = namedSets[target] {
            if members.contains(where: { $0 == subject || entityMatches(subject: subject, target: $0) }) {
                return true
            }
        }
        return lineage[subject]?.contains(target) ?? false
    }

    package func rankInGroup(entity: String, group: OrderingGroup) -> Int? {
        if let r = group.ranks[entity] {
            return r
        }
        var queue: [(String, Int)] = [(entity, 0)]
        var qHead = 0
        var visited: Set<String> = [entity]

        var foundDist: Int?
        var foundRanks: Set<Int> = []

        while qHead < queue.count {
            let (cur, dist) = queue[qHead]
            qHead += 1

            if let fd = foundDist, dist > fd {
                break
            }
            if dist > 0, let r = group.ranks[cur] {
                foundDist = dist
                foundRanks.insert(r)
                continue
            }
            if let parents = directParents[cur] {
                for p in parents where visited.insert(p).inserted {
                    queue.append((p, dist + 1))
                }
            }
        }

        return foundRanks.count == 1 ? foundRanks.first : nil
    }

    package func compareRanks(
        left: String,
        right: String,
        op: CmpOp
    ) -> (result: Bool, groupIdx: Int, leftRank: Int, rightRank: Int)? {
        var lastTie: (Int, Int)?
        for (gIdx, group) in orderings.enumerated() {
            if let rl = rankInGroup(entity: left, group: group),
                let rr = rankInGroup(entity: right, group: group)
            {
                if rl != rr {
                    let res: Bool =
                        switch op {
                        case .lt: rl < rr
                        case .gt: rl > rr
                        case .ltEq: rl <= rr
                        case .gtEq: rl >= rr
                        default: false
                        }
                    return (res, gIdx, rl, rr)
                }
                else {
                    lastTie = (gIdx, rl)
                }
            }
        }
        if let (gIdx, r) = lastTie {
            let res = op == .ltEq || op == .gtEq
            return (res, gIdx, r, r)
        }
        return nil
    }

    private func evalComparison(op: CmpOp, left: String, right: String) -> Bool {
        switch op {
        case .eq, .inSet:
            entityMatches(subject: left, target: right)
        case .notEq, .notIn:
            !entityMatches(subject: left, target: right)
        case .lt, .gt, .ltEq, .gtEq:
            compareRanks(left: left, right: right, op: op)?.result ?? false
        }
    }

    package func evalAction(name: String, args: [String]) throws(Diagnostic) -> Bool {
        if let sol = activeSolve,
            sol.action == name && args.count == 2 && sol.pureMapping,
            let val = sol.assigned[args[0]]
        {
            return val == args[1]
        }
        let key = ActionKey(name: name, arity: args.count)
        if let cache = actionCache[key], cache.contains(args) {
            return true
        }
        var activeStack: Set<ActionCallSig> = []
        return try evalActionOnDemand(name: name, args: args, activeStack: &activeStack)
    }

    private func evalActionOnDemand(
        name: String,
        args: [String],
        activeStack: inout Set<ActionCallSig>
    ) throws(Diagnostic) -> Bool {
        if let sol = activeSolve, sol.action == name && args.count == 2 {
            if let val = sol.assigned[args[0]] {
                if val == args[1] { return true }
                if sol.pureMapping { return false }
            }
        }

        let key = ActionKey(name: name, arity: args.count)
        if let cache = actionCache[key], cache.contains(args) {
            return true
        }

        if !dirty && activeSolve == nil {
            let allInDom =
                !variableSet.isEmpty
                ? args.allSatisfy { variableSet.contains($0) }
                : args.allSatisfy { entitySet.contains($0) }
            let domLen = !variables.isEmpty ? variables.count : entities.count
            if allInDom && saturatingPow(domLen, args.count) <= 25_000 {
                return false
            }
        }

        if dirty {
            let domLen = !variables.isEmpty ? variables.count : entities.count
            if saturatingPow(domLen, args.count) <= 25_000 {
                return false
            }
        }

        let callSig = ActionCallSig(name: name, args: args)
        if !activeStack.insert(callSig).inserted {
            return false
        }
        defer { activeStack.remove(callSig) }

        if let rules = actionRules[key] {
            for rule in rules {
                var env: [String: String] = [:]
                env.reserveCapacity(args.count)
                for (p, v) in zip(rule.params, args) {
                    env[p] = v
                }
                if try evalClosedWithStack(
                    rule.body,
                    env: env,
                    subject: nil,
                    activeStack: &activeStack
                ) {
                    return true
                }
            }
        }
        return false
    }

    // MARK: - Expression Evaluation (with Existential Variable Search)

    private func evalClosed(
        _ expr: Expr,
        env: [String: String],
        subject: String?
    ) throws(Diagnostic) -> Bool {
        var stack: Set<ActionCallSig> = []
        return try evalClosedWithStack(expr, env: env, subject: subject, activeStack: &stack)
    }

    private func evalClosedWithStack(
        _ expr: Expr,
        env: [String: String],
        subject: String?,
        activeStack: inout Set<ActionCallSig>
    ) throws(Diagnostic) -> Bool {
        var existentials: [String] = []
        var seen: Set<String> = []
        collectExistentials(expr, env: env, out: &existentials, seen: &seen)

        if !existentials.isEmpty {
            let dom = domainEntities()
            var extEnv = env
            return try solveExistentials(
                expr,
                vars: existentials,
                idx: 0,
                domain: dom,
                env: &extEnv,
                subject: subject,
                activeStack: &activeStack
            )
        }

        return try evalGround(expr, env: env, subject: subject, activeStack: &activeStack)
    }

    private func collectExistentials(
        _ expr: Expr,
        env: [String: String],
        out: inout [String],
        seen: inout Set<String>
    ) {
        func checkSym(_ s: String) {
            if env[s] == nil && isLogicVarCandidate(s) && s != "_" {
                if seen.insert(s).inserted {
                    out.append(s)
                }
            }
        }

        switch expr {
        case .ident, .subjectOrder, .contradicts, .not, .quantifier:
            break
        case .binary(let op, let left, let right, _):
            if op == .and {
                collectExistentials(left, env: env, out: &out, seen: &seen)
                collectExistentials(right, env: env, out: &out, seen: &seen)
            }
        case .compare(_, let left, let right, _):
            checkSym(left)
            checkSym(right)
        case .distinct(let args, _), .actionCall(_, let args, _):
            for a in args { checkSym(a) }
        }
    }

    private func solveExistentials(
        _ expr: Expr,
        vars: [String],
        idx: Int,
        domain: [String],
        env: inout [String: String],
        subject: String?,
        activeStack: inout Set<ActionCallSig>
    ) throws(Diagnostic) -> Bool {
        if idx == vars.count {
            return try evalGround(expr, env: env, subject: subject, activeStack: &activeStack)
        }
        let variable = vars[idx]
        for cand in domain {
            env[variable] = cand
            if evalPartial(expr, env: env, subject: subject) != false {
                if try solveExistentials(
                    expr,
                    vars: vars,
                    idx: idx + 1,
                    domain: domain,
                    env: &env,
                    subject: subject,
                    activeStack: &activeStack
                ) {
                    env.removeValue(forKey: variable)
                    return true
                }
            }
        }
        env.removeValue(forKey: variable)
        return false
    }

    private func resolve(_ sym: String, env: [String: String]) -> String {
        env[sym] ?? sym
    }

    private func evalGround(
        _ expr: Expr,
        env: [String: String],
        subject: String?,
        activeStack: inout Set<ActionCallSig>
    ) throws(Diagnostic) -> Bool {
        switch expr {
        case .ident(let name, let span):
            guard let subj = subject
            else {
                throw Diagnostic(message: "bare symbol `\(name)` requires a subject", span: span)
            }
            return entityMatches(subject: subj, target: name)

        case .subjectOrder(let op, let right, let span):
            guard let subj = subject
            else {
                throw Diagnostic(message: "ordering expression requires a subject", span: span)
            }
            return evalComparison(op: op, left: subj, right: right)

        case .not(let inner, _):
            return !(try evalClosedWithStack(
                inner,
                env: env,
                subject: subject,
                activeStack: &activeStack
            ))

        case .binary(let op, let left, let right, _):
            switch op {
            case .and:
                if !(try evalClosedWithStack(
                    left,
                    env: env,
                    subject: subject,
                    activeStack: &activeStack
                )) {
                    return false
                }
                return try evalClosedWithStack(
                    right,
                    env: env,
                    subject: subject,
                    activeStack: &activeStack
                )
            case .or:
                if try evalClosedWithStack(
                    left,
                    env: env,
                    subject: subject,
                    activeStack: &activeStack
                ) {
                    return true
                }
                return try evalClosedWithStack(
                    right,
                    env: env,
                    subject: subject,
                    activeStack: &activeStack
                )
            case .xor:
                let l = try evalClosedWithStack(
                    left,
                    env: env,
                    subject: subject,
                    activeStack: &activeStack
                )
                let r = try evalClosedWithStack(
                    right,
                    env: env,
                    subject: subject,
                    activeStack: &activeStack
                )
                return l != r
            case .implies:
                if !(try evalClosedWithStack(
                    left,
                    env: env,
                    subject: subject,
                    activeStack: &activeStack
                )) {
                    return true
                }
                return try evalClosedWithStack(
                    right,
                    env: env,
                    subject: subject,
                    activeStack: &activeStack
                )
            }

        case .compare(let op, let left, let right, _):
            if left == "_" || right == "_" {
                let dom = domainEntities()
                let lCands = left == "_" ? dom : [resolve(left, env: env)]
                let rCands = right == "_" ? dom : [resolve(right, env: env)]
                for 
l in lCands {
                    for r in rCands where evalComparison(op: op, left: l, right: r) {
                        return true
                    }
                }
                return false
            }
            return evalComparison(
                op: op,
                left: resolve(left, env: env),
                right: resolve(right, env: env)
            )

        case .distinct(let args, _):
            var seen: Set<String> = []
            seen.reserveCapacity(args.count)
            for a in args {
                if !seen.insert(resolve(a, env: env)).inserted {
                    return false
                }
            }
            return true

        case .actionCall(let name, let args, _):
            if args.contains("_") {
                let dom = domainEntities()
                let slots = args.map { $0 == "_" ? dom : [resolve($0, env: env)] }
                for tup in cartesianProduct(slots) {
                    if try evalActionOnDemand(name: name, args: tup, activeStack: &activeStack) {
                        return true
                    }
                }
                return false
            }
            let resolved = args.map { resolve($0, env: env) }
            return try evalActionOnDemand(name: name, args: resolved, activeStack: &activeStack)

        case .quantifier(let kind, let variable, let domName, let body, _):
            let cands = domain(for: domName)
            var qEnv = env
            switch kind {
            case .all:
                for c in cands {
                    qEnv[variable] = c
                    if !(try evalClosedWithStack(
                        body,
                        env: qEnv,
                        subject: subject,
                        activeStack: &activeStack
                    )) {
                        return false
                    }
                }
                return true

            case .any:
                for c in cands {
                    qEnv[variable] = c
                    if try evalClosedWithStack(
                        body,
                        env: qEnv,
                        subject: subject,
                        activeStack: &activeStack
                    ) {
                        return true
                    }
                }
                return false

            case .no:
                for c in cands {
                    qEnv[variable] = c
                    if try evalClosedWithStack(
                        body,
                        env: qEnv,
                        subject: subject,
                        activeStack: &activeStack
                    ) {
                        return false
                    }
                }
                return true

            case .one:
                var matches = 0
                for c in cands {
                    qEnv[variable] = c
                    if try evalClosedWithStack(
                        body,
                        env: qEnv,
                        subject: subject,
                        activeStack: &activeStack
                    ) {
                        matches += 1
                        if matches > 1 { return false }
                    }
                }
                return matches == 1
            }

        case .contradicts(let stmts, _):
            var fork = self
            fork.activeSolve = nil
            let subStmts = stmts.map { substituteStmt($0, env: env) }
            do {
                _ = try fork.executeProgram(subStmts)
                return false
            }
            catch {
                if error.isContradiction {
                    return true
                }
                throw error
            }
        }
    }

    // MARK: - 3-Valued Kleene Partial Evaluator for Early Pruning

    private func isBoundOrConst(_ sym: String, env: [String: String]) -> Bool {
        env[sym] != nil || isKnownSymbol(sym)
    }

    private func evalPartial(
        _ expr: Expr,
        env: [String: String],
        subject: String?
    ) -> Bool? {
        switch expr {
        case .ident(let name, _):
            guard let subject else { return nil }
            return entityMatches(subject: subject, target: name)

        case .subjectOrder(let op, let right, _):
            guard let subject else { return nil }
            return evalComparison(op: op, left: subject, right: right)

        case .not(let inner, _):
            guard let b = evalPartial(inner, env: env, subject: subject)
            else { return nil }
            return !b

        case .binary(let op, let left, let right, _):
            let l = evalPartial(left, env: env, subject: subject)
            let r = evalPartial(right, env: env, subject: subject)
            switch op {
            case .and:
                if l == false || r == false { return false }
                if l == true && r == true { return true }
                return nil
            case .or:
                if l == true || r == true { return true }
                if l == false && r == false { return false }
                return nil
            case .xor:
                if let a = l, let b = r { return a != b }
                return nil
            case .implies:
                if l == false || r == true { return true }
                if l == true && r == false { return false }
                return nil
            }

        case .compare(let op, let left, let right, _):
            if left == "_" || right == "_" { return nil }
            if isBoundOrConst(left, env: env) && isBoundOrConst(right, env: env) {
                return evalComparison(
                    op: op,
                    left: resolve(left, env: env),
                    right: resolve(right, env: env)
                )
            }
            return nil

        case .distinct(let args, _):
            var seen: Set<String> = []
            var allBound = true
            for a in args {
                if a != "_" && isBoundOrConst(a, env: env) {
                    if !seen.insert(resolve(a, env: env)).inserted {
                        return false
                    }
                }
                else {
                    allBound = false
                }
            }
            return allBound ? true : nil

        case .actionCall(let name, let args, _):
            guard args.allSatisfy({ $0 != "_" && isBoundOrConst($0, env: env) })
            else {
                return nil
            }
            let resolved = args.map { resolve($0, env: env) }

            if let sol = activeSolve, sol.action == name && resolved.count == 2 {
                let x = resolved[0]
                let y = resolved[1]
                if let val = sol.assigned[x] {
                    if val == y { return true }
                    if sol.pureMapping { return false }
                    return nil
                }
                if sol.pureMapping {
                    if !sol.domainSet.contains(x) {
                        let key = ActionKey(name: name, arity: 2)
                        return actionCache[key]?.contains(resolved) ?? false
                    }
                    if !sol.codomainSet.contains(y) { return false }
                    if sol.distinctTarget && sol.usedTargets.contains(y) { return false }
                }
                return nil
            }

            let key = ActionKey(name: name, arity: resolved.count)
            if !dirty && activeSolve == nil {
                return try? evalAction(name: name, args: resolved)
            }
            else if dirty {
                return actionCache[key]?.contains(resolved) ?? false
            }
            else if actionRules[key]?.isEmpty ?? true {
                return actionCache[key]?.contains(resolved) ?? false
            }
            else {
                return nil
            }

        case .quantifier(let kind, let variable, let domName, let body, _):
            let cands = domain(for: domName)
            var qEnv = env
            switch kind {
            case .all:
                var allTrue = true
                for c in cands {
                    qEnv[variable] = c
                    switch evalPartial(body, env: qEnv, subject: subject) {
                    case false: return false
                    case true: break
                    case nil: allTrue = false
                    }
                }
                return allTrue ? true : nil

            case .any:
                var allFalse = true
                for c in cands {
                    qEnv[variable] = c
                    switch evalPartial(body, env: qEnv, subject: subject) {
                    case true: return true
                    case false: break
                    case nil: allFalse = false
                    }
                }
                return allFalse ? false : nil

            case .no:
                var allFalse = true
                for c in cands {
                    qEnv[variable] = c
                    switch evalPartial(body, env: qEnv, subject: subject) {
                    case true: return false
                    case false: break
                    case nil: allFalse = false
                    }
                }
                return allFalse ? true : nil

            case .one:
                var trueCount = 0
                var unknownCount = 0
                for c in cands {
                    qEnv[variable] = c
                    switch evalPartial(body, env: qEnv, subject: subject) {
                    case true:
                        trueCount += 1
                        if trueCount > 1 { return false }
                    case false:
                        break
                    case nil:
                        unknownCount += 1
                    }
                }
                if trueCount == 0 && unknownCount == 0 { return false }
                if trueCount == 1 && unknownCount == 0 { return true }
                return nil
            }

        case .contradicts:
            return nil
        }
    }

    // MARK: - Relational Constraint Solver (`solve`)

    private mutating func solveRelation(_ query: SolveQuery) throws(Diagnostic) -> ExecOutput {
        try ensureMaterialized()

        guard isKnownSymbol(query.domain) else {
            throw unknownSymbolError(query.domain, span: query.span)
        }
        guard isKnownSymbol(query.codomain) else {
            throw unknownSymbolError(query.codomain, span: query.span)
        }

        let domItems = domain(for: query.domain)
        if domItems.isEmpty {
            throw Diagnostic(
                message: "source domain `\(query.domain)` in `solve` has no members",
                span: query.span
            )
        }
        let codItems = domain(for: query.codomain)
        if codItems.isEmpty {
            throw Diagnostic(
                message: "target domain `\(query.codomain)` in `solve` has no members",
                span: query.span
            )
        }

        if query.distinctTarget && codItems.count < domItems.count {
            return .solveResults(
                action: query.action,
                domain: query.domain,
                codomain: query.codomain,
                pairs: nil
            )
        }

        let domainSet = Set(domItems)
        let codomainSet = Set(codItems)
        let key = ActionKey(name: query.action, arity: 2)
        let pureMapping =
            actionTraits[query.action] == nil && (actionRules[key]?.isEmpty ?? true)

        var candidatesPerItem: [String: [String]] = [:]
        let existingFacts = actionFacts[key] ?? []

        for d in domItems {
            let pinned = existingFacts.filter { $0.count == 2 && $0[0] == d }.map { $0[1] }
            if pinned.isEmpty {
                candidatesPerItem[d] = codItems
            }
            else if pinned.count == 1 && codomainSet.contains(pinned[0]) {
                candidatesPerItem[d] = pinned
            }
            else {
                return .solveResults(
                    action: query.action,
                    domain: query.domain,
                    codomain: query.codomain,
                    pairs: nil
                )
            }
        }

        var searchOrder = domItems
        searchOrder.sort { (candidatesPerItem[$0]?.count ?? 0) < (candidatesPerItem[$1]?.count ?? 0) }

        activeSolve = ActiveSolve(
            action: query.action,
            domainSet: domainSet,
            codomainSet: codomainSet,
            distinctTarget: query.distinctTarget,
            pureMapping: pureMapping,
            assigned: Dictionary(minimumCapacity: domItems.count),
            usedTargets: Set(minimumCapacity: domItems.count)
        )

        if let cond = query.condition {
            do {
                try validateExprSymbols(cond, bound: [], allowImplicitSubject: false)
            }
            catch {
                activeSolve = nil
                throw error
            }
        }

        let found: Bool
        let solState: ActiveSolve
        do {
            found = try backtrackSolve(
                query: query,
                searchOrder: searchOrder,
                candidatesPerItem: candidatesPerItem,
                idx: 0
            )
            solState = activeSolve!
            activeSolve = nil
        }
        catch {
            activeSolve = nil
            throw error
        }

        if found {
            let orderedPairs = domItems.map { ($0, solState.assigned[$0]!) }
            recordDef(name: query.action, span: query.span, kind: .action, overwriteKind: false)
            var list = actionFacts[key, default: []]
            for (src, dst) in orderedPairs {
                let tup = [src, dst]
                if !list.contains(tup) {
                    list.append(tup)
                }
            }
            actionFacts[key] = list
            dirty = true
            try ensureMaterialized()

            return .solveResults(
                action: query.action,
                domain: query.domain,
                codomain: query.codomain,
                pairs: orderedPairs
            )
        }
        else {
            return .solveResults(
                action: query.action,
                domain: query.domain,
                codomain: query.codomain,
                pairs: nil
            )
        }
    }

    private mutating func backtrackSolve(
        query: SolveQuery,
        searchOrder: [String],
        candidatesPerItem: [String: [String]],
        idx: Int
    ) throws(Diagnostic) -> Bool {
        if idx == searchOrder.count {
            let pure =
                (activeSolve?.pureMapping ?? false)
                && constraints.isEmpty
                && derivedConcepts.isEmpty
                && actionRules.isEmpty

            if pure {
                if let cond = query.condition {
                    return try evalClosed(cond, env: [:], subject: nil)
                }
                return true
            }

            var fork = self
            let assigned = fork.activeSolve!.assigned
            fork.activeSolve = nil
            let key = ActionKey(name: query.action, arity: 2)
            var list = fork.actionFacts[key, default: []]
            for (src, dst) in assigned {
                let tup = [src, dst]
                if !list.contains(tup) {
                    list.append(tup)
                }
            }
            fork.actionFacts[key] = list
            fork.dirty = true
            do {
                try fork.ensureMaterialized()
                if let cond = query.condition {
                    return try fork.evalClosed(cond, env: [:], subject: nil)
                }
                return true
            }
            catch {
                if error.isContradiction {
                    return false
                }
                throw error
            }
        }

        let src = searchOrder[idx]
        let cands = candidatesPerItem[src]!
        for dst in cands {
            if activeSolve!.distinctTarget && activeSolve!.usedTargets.contains(dst) {
                continue
            }
            activeSolve!.assigned[src] = dst
            if activeSolve!.distinctTarget {
                activeSolve!.usedTargets.insert(dst)
            }

            let prune =
                if let cond = query.condition {
                    evalPartial(cond, env: [:], subject: nil) == false
                }
                else {
                    false
                }

            if !prune,
                try backtrackSolve(
                    query: query,
                    searchOrder: searchOrder,
                    candidatesPerItem: candidatesPerItem,
                    idx: idx + 1
                )
            {
                return true
            }

            activeSolve!.assigned.removeValue(forKey: src)
            if activeSolve!.distinctTarget {
                activeSolve!.usedTargets.remove(dst)
            }
        }
        return false
    }

    // MARK: - `find` Solver

    private func solveFind(_ query: FindQuery) throws(Diagnostic) -> [[String]] {
        var bound: Set<String> = []
        for v in query.vars {
            if !bound.insert(v.name).inserted {
                throw Diagnostic(
                    message: "duplicate query variable `\(v.name)` in `find`",
                    span: query.span
                )
            }
            if let dom = v.domain, !isKnownSymbol(dom) {
                throw unknownSymbolError(dom, span: query.span)
            }
        }
        if let cond = query.condition {
            try validateExprSymbols(cond, bound: bound, allowImplicitSubject: false)
        }

        let domains = query.vars.map { domain(for: $0.domain) }
        var env: [String: String] = [:]
        env.reserveCapacity(query.vars.count)
        var results: [[String]] = []
        try searchFindRec(query: query, domains: domains, idx: 0, env: &env, results: &results)
        return results
    }

    private func searchFindRec(
        query: FindQuery,
        domains: [[String]],
        idx: Int,
        env: inout [String: String],
        results: inout [[String]]
    ) throws(Diagnostic) {
        if idx == query.vars.count {
            let ok =
                if let cond = query.condition {
                    try evalClosed(cond, env: env, subject: nil)
                }
                else {
                    true
                }
            if ok {
                results.append(query.vars.map { env[$0.name]! })
            }
            return
        }

        let varName = query.vars[idx].name
        for cand in domains[idx] {
            env[varName] = cand
            let prune =
                if let cond = query.condition {
                    evalPartial(cond, env: env, subject: nil) == false
                }
                else {
                    false
                }
            if !prune {
                try searchFindRec(
                    query: query,
                    domains: domains,
                    idx: idx + 1,
                    env: &env,
                    results: &results
                )
            }
        }
        env.removeValue(forKey: varName)
    }

    // MARK: - Proof Tree Generator (`explain`)

    private func explainExprRec(
        _ expr: Expr,
        env: [String: String],
        subject: String?,
        visitedActions: inout Set<ActionCallSig>
    ) throws(Diagnostic) -> Proof {
        switch expr {
        case .ident(let name, _):
            let subj = subject ?? "?"
            let res = entityMatches(subject: subj, target: name)
            return Proof(
                summary: "\(subj) == \(name) (\(describeMatch(left: subj, right: name, matched: res)))",
                result: res
            )

        case .subjectOrder(let op, let right, _):
            return explainComparison(op: op, left: subject ?? "?", right: right)

        case .not(let inner, _):
            let child = try explainExprRec(
                inner,
                env: env,
                subject: subject,
                visitedActions: &visitedActions
            )
            return Proof(
                summary: "not (\(substituteExprStr(inner, env: env)))",
                result: !child.result,
                children: [child]
            )

        case .binary(let op, let left, let right, _):
            let lp = try explainExprRec(
                left,
                env: env,
                subject: subject,
                visitedActions: &visitedActions
            )
            let rp = try explainExprRec(
                right,
                env: env,
                subject: subject,
                visitedActions: &visitedActions
            )
            let res: Bool =
                switch op {
                case .and: lp.result && rp.result
                case .or: lp.result || rp.result
                case .xor: lp.result != rp.result
                case .implies: !lp.result || rp.result
                }
            return Proof(
                summary: substituteExprStr(expr, env: env),
                result: res,
                children: [lp, rp]
            )

        case .compare(let op, let left, let right, _):
            return explainComparison(
                op: op,
                left: resolve(left, env: env),
                right: resolve(right, env: env)
            )

        case .distinct(let args, _):
            let resolved = args.map { resolve($0, env: env) }
            let res = try evalClosed(expr, env: env, subject: subject)
            return Proof(
                summary: "distinct(\(resolved.joined(separator: ", ")))",
                result: res
            )

        case .actionCall(let name, let args, _):
            let resolved = args.map { resolve($0, env: env) }
            let res = try evalAction(name: name, args: resolved)
            let summary = "\(name): \(resolved.joined(separator: " -> "))"
            let key = ActionKey(name: name, arity: resolved.count)

            if actionFacts[key]?.contains(resolved) ?? false {
                return Proof(summary: "\(summary) (declared fact)", result: true)
            }

            if res && resolved.count == 2, let traits = actionTraits[name] {
                let rev = [resolved[1], resolved[0]]
                if traits.contains(.symmetric) && (actionFacts[key]?.contains(rev) ?? false) {
                    return Proof(
                        summary: "\(summary) (via symmetric `\(name): \(rev[0]) -> \(rev[1])`)",
                        result: true
                    )
                }
                if traits.contains(.transitive), let cached = actionCache[key] {
                    for mid in domainEntities() {
                        if mid != resolved[0]
                            && mid != resolved[1]
                            && cached.contains([resolved[0], mid])
                            && cached.contains([mid, resolved[1]])
                        {
                            return Proof(
                                summary:
                                    "\(summary) (via transitive `\(resolved[0])` -> `\(mid)` -> `\(resolved[1])`)",
                                result: true
                            )
                        }
                    }
                }
            }

            let callSig = ActionCallSig(name: name, args: resolved)
            if !visitedActions.insert(callSig).inserted {
                return Proof(summary: summary, result: res)
            }
            defer { visitedActions.remove(callSig) }

            var children: [Proof] = []
            if let rules = actionRules[key] {
                for rule in rules {
                    var ruleEnv: [String: String] = [:]
                    for (p, v) in zip(rule.params, resolved) {
                        ruleEnv[p] = v
                    }
                    var existentials: [String] = []
                    var seen: Set<String> = []
                    collectExistentials(rule.body, env: ruleEnv, out: &existentials, seen: &seen)
                    if existentials.isEmpty {
                        let sub = try explainExprRec(
                            rule.body,
                            env: ruleEnv,
                            subject: nil,
                            visitedActions: &visitedActions
                        )
                        if !res || sub.result {
                            children.append(sub)
                            if res { break }
                        }
                    }
                    else if res {
                        let dom = domainEntities()
                        if let witEnv = try findWitnessEnv(
                            rule.body,
                            vars: existentials,
                            idx: 0,
                            domain: dom,
                            env: &ruleEnv
                        ) {
                            let witDesc = existentials.compactMap { v in
                                witEnv[v].map { "\(v) = \($0)" }
                            }
                            var sub = try explainExprRec(
                                rule.body,
                                env: witEnv,
                                subject: nil,
                                visitedActions: &visitedActions
                            )
                            sub.summary =
                                "\(sub.summary) [witness \(witDesc.joined(separator: ", "))]"
                            children.append(sub)
                            break
                        }
                    }
                }
            }

            return Proof(summary: summary, result: res, children: children)

        case .quantifier(let kind, let variable, let domName, let body, _):
            let res = try evalClosed(expr, env: env, subject: subject)
            let cands = domain(for: domName)
            var qEnv = env
            var children: [Proof] = []

            switch (kind, res) {
            case (.all, false):
                for c in cands {
                    qEnv[variable] = c
                    if !(try evalClosed(body, env: qEnv, subject: subject)) {
                        var sub = try explainExprRec(
                            body,
                            env: qEnv,
                            subject: subject,
                            visitedActions: &visitedActions
                        )
                        sub.summary = "counterexample \(variable) = \(c): \(sub.summary)"
                        children.append(sub)
                        break
                    }
                }

            case (.any, true), (.one, true):
                for c in cands {
                    qEnv[variable] = c
                    if try evalClosed(body, env: qEnv, subject: subject) {
                        var sub = try explainExprRec(
                            body,
                            env: qEnv,
                            subject: subject,
                            visitedActions: &visitedActions
                        )
                        sub.summary = "witness \(variable) = \(c): \(sub.summary)"
                        children.append(sub)
                        break
                    }
                }

            case (.no, false):
                for c in cands {
                    qEnv[variable] = c
                    if try evalClosed(body, env: qEnv, subject: subject) {
                        var sub = try explainExprRec(
                            body,
                            env: qEnv,
                            subject: subject,
                            visitedActions: &visitedActions
                        )
                        sub.summary = "violation \(variable) = \(c): \(sub.summary)"
                        children.append(sub)
                        break
                    }
                }

            default:
                break
            }

            return Proof(
                summary: substituteExprStr(expr, env: env),
                result: res,
                children: children
            )

        case .contradicts(let stmts, _):
            var fork = self
            fork.activeSolve = nil
            let subStmts = stmts.map { substituteStmt($0, env: env) }
            do {
                _ = try fork.executeProgram(subStmts)
                return Proof(
                    summary: "contradicts { ... } (consistent — all constraints held)",
                    result: false
                )
            }
            catch {
                if error.isContradiction {
                    return Proof(
                        summary: "contradicts { ... } (\(error.message))",
                        result: true
                    )
                }
                throw error
            }
        }
    }

    private func findWitnessEnv(
        _ expr: Expr,
        vars: [String],
        idx: Int,
        domain: [String],
        env: inout [String: String]
    ) throws(Diagnostic) -> [String: String]? {
        if idx == vars.count {
            return (try evalClosed(expr, env: env, subject: nil)) ? env : nil
        }
        let variable = vars[idx]
        for cand in domain {
            env[variable] = cand
            if evalPartial(expr, env: env, subject: nil) != false {
                if let found = try findWitnessEnv(
                    expr,
                    vars: vars,
                    idx: idx + 1,
                    domain: domain,
                    env: &env
                ) {
                    env.removeValue(forKey: variable)
                    return found
                }
            }
        }
        env.removeValue(forKey: variable)
        return nil
    }

    private func explainComparison(op: CmpOp, left: String, right: String) -> Proof {
        let res = evalComparison(op: op, left: left, right: right)
        let detail: String
        switch op {
        case .eq, .inSet:
            detail = describeMatch(left: left, right: right, matched: res)
        case .notEq, .notIn:
            detail = describeMatch(left: left, right: right, matched: !res)
        case .lt, .gt, .ltEq, .gtEq:
            if let (_, gIdx, rl, rr) = compareRanks(left: left, right: right, op: op) {
                let grp = orderings[gIdx]
                detail =
                    "rank \(rl + 1) vs rank \(rr + 1) in [\(grp.items.joined(separator: " < "))]"
            }
            else {
                detail = "no shared `[ ... ]` ordering"
            }
        }
        return Proof(summary: "\(left) \(op) \(right) (\(detail))", result: res)
    }

    private func describeMatch(left: String, right: String, matched: Bool) -> String {
        if left == right { return "identical symbol" }
        if let members = namedSets[right] {
            if matched {
                return "`\(left)` is in set `\(right)` = { \(members.joined(separator: ", ")) }"
            }
            else {
                return "`\(left)` not in set `\(right)` = { \(members.joined(separator: ", ")) }"
            }
        }
        if matched {
            if let chain = findLineagePath(start: left, target: right) {
                return "via \(chain.joined(separator: " <- "))"
            }
            else if let comps = components[left] {
                for ruleName in composeRules.keys.sorted() {
                    if entityMatches(subject: left, target: ruleName) {
                        if ruleName == right {
                            return
                                "composed of `\(comps.joined(separator: " + "))` matching `\(ruleName)`"
                        }
                        else if let chain = findLineagePath(start: ruleName, target: right) {
                            return
                                "composed of `\(comps.joined(separator: " + "))` => \(chain.joined(separator: " <- "))"
                        }
                    }
                }
                return "`\(left)` satisfies derived rule `\(right)`"
            }
            else {
                return "`\(left)` satisfies derived rule `\(right)`"
            }
        }
        else {
            let labels = lineage[left].map { $0.sorted() } ?? [left]
            return "`\(left)` carries {\(labels.joined(separator: ", "))}"
        }
    }

    private func findLineagePath(start: String, target: String) -> [String]? {
        var queue: [[String]] = [[start]]
        var qHead = 0
        var visited: Set<String> = [start]

        while qHead < queue.count {
            let path = queue[qHead]
            qHead += 1
            let cur = path[path.count - 1]
            if cur == target { return path }
            if let parents = directParents[cur] {
                for p in parents where visited.insert(p).inserted {
                    queue.append(path + [p])
                }
            }
        }
        return nil
    }

    private func substituteExprStr(_ expr: Expr, env: [String: String]) -> String {
        switch expr {
        case .ident(let n, _):
            resolve(n, env: env)
        case .not(let inner, _):
            "not (\(substituteExprStr(inner, env: env)))"
        case .binary(let op, let left, let right, _):
            "(\(substituteExprStr(left, env: env)) \(op) \(substituteExprStr(right, env: env)))"
        case .compare(let op, let left, let right, _):
            "\(resolve(left, env: env)) \(op) \(resolve(right, env: env))"
        case .subjectOrder(let op, let right, _):
            "\(op) \(resolve(right, env: env))"
        case .distinct(let args, _):
            "distinct(\(args.map { resolve($0, env: env) }.joined(separator: ", ")))"
        case .actionCall(let name, let args, _):
            "\(name): \(args.map { resolve($0, env: env) }.joined(separator: " -> "))"
        case .quantifier(let kind, let variable, let domain, let body, _):
            if let d = domain {
                "\(kind) \(variable) in \(d): \(substituteExprStr(body, env: env))"
            }
            else {
                "\(kind) \(variable): \(substituteExprStr(body, env: env))"
            }
        case .contradicts(let stmts, _):
            "contradicts { \(stmts.count) statement\(stmts.count == 1 ? "" : "s") }"
        }
    }
}

// MARK: - Package Utility Functions

package func cartesianProduct(_ slots: [[String]]) -> [[String]] {
    var acc: [[String]] = [[]]
    for slot in slots {
        var next: [[String]] = []
        next.reserveCapacity(acc.count * slot.count)
        for prefix in acc {
            for item in slot {
                next.append(prefix + [item])
            }
        }
        acc = next
    }
    return acc
}

package func powerTuples(domain: [String], arity: Int) -> [[String]] {
    cartesianProduct(Array(repeating: domain, count: arity))
}

package func saturatingPow(_ base: Int, _ exp: Int) -> Int {
    if exp == 0 { return 1 }
    if base == 0 { return 0 }
    var result = 1
    for _ in 0..<exp {
        let (prod, overflow) = result.multipliedReportingOverflow(by: base)
        if overflow { return Int.max }
        result = prod
    }
    return result
}

package func editDistance(_ a: String, _ b: String) -> Int {
    let ac = Array(a.unicodeScalars)
    let bc = Array(b.unicodeScalars)
    var dp = Array(0...bc.count)
    for (i, ca) in ac.enumerated() {
        var prev = dp[0]
        dp[0] = i + 1
        for (j, cb) in bc.enumerated() {
            let temp = dp[j + 1]
            let cost = ca == cb ? 0 : 1
            dp[j + 1] = min(dp[j] + 1, dp[j + 1] + 1, prev + cost)
            prev = temp
        }
    }
    return dp[bc.count]
}

package func canonicalizePath(_ path: String) -> String? {
    guard let ptr = realpath(path, nil)
    else { return nil }
    defer { free(ptr) }
    return String(cString: ptr)
}

package func parentDirectory(of path: String) -> String? {
    var trimmed = path
    while trimmed.count > 1 && trimmed.hasSuffix("/") {
        trimmed.removeLast()
    }
    guard let slashIdx = trimmed.lastIndex(of: "/")
    else {
        return nil
    }
    if slashIdx == trimmed.startIndex {
        return "/"
    }
    return String(trimmed[..<slashIdx])
}

package func joinPath(_ base: String, _ rel: String) -> String {
    if rel.hasPrefix("/") { return rel }
    if base.isEmpty { return rel }
    if base.hasSuffix("/") { return base + rel }
    return "\(base)/\(rel)"
}

extension String {
    package func trimmingTrailingWhitespace() -> String {
        var end = endIndex
        while end > startIndex {
            let prev = index(before: end)
            if self[prev].isWhitespace {
                end = prev
            }
            else {
                break
            }
        }
        return String(self[..<end])
    }
}

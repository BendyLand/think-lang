public struct Span: Equatable, Hashable, Sendable {
    public var line: Int
    public var col: Int

    public static let zero = Span(line: 0, col: 0)

    public init(line: Int = 0, col: Int = 0) {
        self.line = line
        self.col = col
    }
}

public enum FactRHS: Equatable, Sendable {
    /// `parent <- person`
    case single(String)
    /// `timmy <- alice + bob`
    case composite([String])
    /// `alice <- { employee, contractor }`
    case labels([String])
}

public struct GroupItem: Equatable, Sendable {
    public var name: String
    public var rhs: FactRHS?
    public var span: Span

    public init(name: String, rhs: FactRHS?, span: Span) {
        self.name = name
        self.rhs = rhs
        self.span = span
    }
}

public struct ComposePart: Equatable, Sendable {
    public var label: String
    public var distinct: Bool

    public init(label: String, distinct: Bool) {
        self.label = label
        self.distinct = distinct
    }
}

public struct VarSpec: Equatable, Sendable {
    public var name: String
    public var domain: String?

    public init(name: String, domain: String?) {
        self.name = name
        self.domain = domain
    }
}

public struct FindQuery: Equatable, Sendable {
    public var vars: [VarSpec]
    public var condition: Expr?
    public var span: Span

    public init(vars: [VarSpec], condition: Expr?, span: Span) {
        self.vars = vars
        self.condition = condition
        self.span = span
    }
}

public enum RelTrait: String, Equatable, Hashable, Sendable, CustomStringConvertible {
    case symmetric
    case transitive

    public var description: String { rawValue }
}

public enum SetOp: String, Equatable, Sendable, CustomStringConvertible {
    case union = "|"
    case intersect = "&"
    case diff = "\\"

    public var description: String { rawValue }
}

public indirect enum SetExpr: Equatable, Sendable, CustomStringConvertible {
    /// Explicit set literal: `{ alice, bob, carol }`
    case literal([String], Span)
    /// Named set, label, or concept domain reference: `staff`, `leadership`
    case ref(String, Span)
    /// Binary set algebra operation: `A | B`, `A & B`, `A \ B`
    case binary(op: SetOp, left: SetExpr, right: SetExpr, span: Span)

    public var description: String {
        switch self {
        case .literal(let items, _):
            "{ \(items.joined(separator: ", ")) }"
        case .ref(let name, _):
            name
        case .binary(let op, let left, let right, _):
            "(\(left) \(op) \(right))"
        }
    }
}

public enum RetractTarget: Equatable, Sendable {
    /// `without alice <- associate` or `without alice <- { eng, public }`
    case fact(name: String, rhs: FactRHS)
    /// `without parent_of: alice -> emma`
    case actionFact(name: String, argSets: [[String]])
}

public struct SolveQuery: Equatable, Sendable {
    public var action: String
    public var domain: String
    public var codomain: String
    public var distinctTarget: Bool
    public var condition: Expr?
    public var span: Span

    public init(
        action: String,
        domain: String,
        codomain: String,
        distinctTarget: Bool,
        condition: Expr?,
        span: Span
    ) {
        self.action = action
        self.domain = domain
        self.codomain = codomain
        self.distinctTarget = distinctTarget
        self.condition = condition
        self.span = span
    }
}

public indirect enum Stmt: Equatable, Sendable {
    /// Import another `.th` file: `use "policy.th"`
    case use(path: String, span: Span)
    /// Bare atom creation: `employer`
    case dataDecl(name: String, span: Span)
    /// Fact assignment: `parent <- person` or `timmy <- alice + bob`
    case fact(name: String, rhs: FactRHS, span: Span)
    /// Fact retraction (typically inside `given { ... }`): `without alice <- associate`
    case without(target: RetractTarget, span: Span)
    /// Ordered collection `[ a <- x, b <- x ]` or `[ a, b ] <- x` or `[ a, b, c ]`
    case orderedGroup(items: [GroupItem], sharedRHS: FactRHS?, span: Span)
    /// Unordered group `{ a, b } <- x` or `{ a <- x, b <- y }`
    case setGroup(items: [GroupItem], sharedRHS: FactRHS?, span: Span)
    /// Named set collection or set algebra expression:
    /// `staff = { alice, bob, carol }` or `eligible = (staff | contractors) \ leadership`
    case namedSet(name: String, expr: SetExpr, span: Span)
    /// Composition rule: `child = parent + distinct parent`
    case composeRule(name: String, parts: [ComposePart], span: Span)
    /// Concept / constraint rule: `employee = not employer` or `leadership = manager or upper-manager`
    case conceptRule(name: String, expr: Expr, span: Span)
    /// Query result bound to a named set: `promotable = find X where can_promote: manager -> X`
    case queryAssign(name: String, query: FindQuery, span: Span)
    /// Ground relational fact: `parent_of: alice -> charlie` or `likes: alice -> { bob, carol }`
    case actionFact(name: String, argSets: [[String]], span: Span)
    /// Parameterized relational rule: `manages: A -> B = ...`
    case actionRule(name: String, params: [String], body: Expr, span: Span)
    /// Relational algebraic trait declaration: `symmetric friends`, `transitive reaches`
    case traitDecl(kind: RelTrait, targets: [String], span: Span)
    /// Scoped hypothetical ("what-if") reasoning block: `given { ... }`
    case given(body: [Stmt], span: Span)
    /// Relational constraint solver: `solve assigned: shift -> engineer where ...`
    case solve(SolveQuery)
    /// Truth / binding check: `? pays: company -> associate` or `check ...`
    case check(expr: Expr, span: Span)
    /// Step-by-step reasoning explanation: `explain can_promote: manager -> associate`
    case explain(expr: Expr, span: Span)
    /// Self-checking script assertion: `assert company > associate`
    case assert(expr: Expr, span: Span)
    /// Declarative LINQ/SQL-style query: `find A, B in staff where manages: A -> B`
    case find(FindQuery)
    /// Enumerate valid combinations matching a composition rule: `possible child`
    case possible(target: String, span: Span)
}

public enum CmpOp: String, Equatable, Sendable, CustomStringConvertible {
    case eq = "=="
    case notEq = "!="
    case inSet = "in"
    case notIn = "not in"
    case lt = "<"
    case gt = ">"
    case ltEq = "<="
    case gtEq = ">="

    public var description: String { rawValue }
}

public enum LogicOp: String, Equatable, Sendable, CustomStringConvertible {
    case and = "and"
    case or = "or"
    case xor = "xor"
    case implies = "=>"

    public var description: String { rawValue }
}

public enum QuantKind: String, Equatable, Sendable, CustomStringConvertible {
    case all
    case any
    case no
    case one

    public var description: String { rawValue }
}

public indirect enum Expr: Equatable, Sendable, CustomStringConvertible {
    /// Identifier (used in implicit-subject expressions like `not employer`)
    case ident(String, Span)
    /// Prefix negation: `not <expr>`
    case not(Expr, Span)
    /// Binary boolean connective: `and`, `or`, `xor`, `=>`
    case binary(op: LogicOp, left: Expr, right: Expr, span: Span)
    /// Comparison between two symbolic terms: `A == company`, `A > B`, `X in staff`
    case compare(op: CmpOp, left: String, right: String, span: Span)
    /// Implicit-subject ordering shorthand, e.g. `senior = > associate`
    case subjectOrder(op: CmpOp, right: String, span: Span)
    /// Pairwise distinctness predicate: `distinct(A, B, C)`
    case distinct(args: [String], span: Span)
    /// Action invocation: `manages(A, B)` or `manages: A -> B`
    case actionCall(name: String, args: [String], span: Span)
    /// Bounded quantifier: `all X in staff: ...`, `any X: ...`, `no X in docs: ...`, `one X in role: ...`
    case quantifier(kind: QuantKind, variable: String, domain: String?, body: Expr, span: Span)
    /// Hypothetical contradiction check: `contradicts { intern <- employer }`
    case contradicts(stmts: [Stmt], span: Span)

    public var span: Span {
        switch self {
        case .ident(_, let s),
            .not(_, let s),
            .binary(_, _, _, let s),
            .compare(_, _, _, let s),
            .subjectOrder(_, _, let s),
            .distinct(_, let s),
            .actionCall(_, _, let s),
            .quantifier(_, _, _, _, let s),
            .contradicts(_, let s):
            return s
        }
    }

    public var description: String {
        switch self {
        case .ident(let name, _):
            return name
        case .not(let inner, _):
            switch inner {
            case .ident, .distinct, .contradicts:
                return "not \(inner)"
            default:
                return "not (\(inner))"
            }
        case .binary(let op, let left, let right, _):
            return "(\(left) \(op) \(right))"
        case .compare(let op, let left, let right, _):
            return "\(left) \(op) \(right)"
        case .subjectOrder(let op, let right, _):
            return "\(op) \(right)"
        case .distinct(let args, _):
            return "distinct(\(args.joined(separator: ", ")))"
        case .actionCall(let name, let args, _):
            return "\(name): \(args.joined(separator: " -> "))"
        case .quantifier(let kind, let variable, let domain, let body, _):
            if let domain {
                return "\(kind) \(variable) in \(domain): \(body)"
            }
            else {
                return "\(kind) \(variable): \(body)"
            }
        case .contradicts(let stmts, _):
            return "contradicts { \(stmts.count) statement\(stmts.count == 1 ? "" : "s") }"
        }
    }
}

package func splitLines(_ text: String) -> [String] {
    if text.isEmpty { return [] }
    var raw = text.split(separator: "\n", omittingEmptySubsequences: false)
    if text.hasSuffix("\n") {
        raw.removeLast()
    }
    return raw.map { sub in
        if sub.hasSuffix("\r") {
            return String(sub.dropLast())
        }
        return String(sub)
    }
}

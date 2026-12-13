public enum Parser {
    public static func parse(_ source: String) throws(Diagnostic) -> [Stmt] {
        let tokens = try Lexer.lex(source)
        var state = ParserState(tokens: tokens)
        return try state.parseProgram()
    }
}

private struct ParserState {
    let tokens: [Token]
    var pos: Int = 0

    func peek() -> Token {
        pos < tokens.count ? tokens[pos] : tokens[tokens.count - 1]
    }

    func peek(_ offset: Int) -> Token {
        let idx = pos + offset
        return idx < tokens.count ? tokens[idx] : tokens[tokens.count - 1]
    }

    func peekNonNewline() -> (offset: Int, token: Token) {
        var off = 0
        while peek(off).kind == .newline {
            off += 1
        }
        return (off, peek(off))
    }

    @discardableResult
    mutating func bump() -> Token {
        let tok = peek()
        if pos + 1 < tokens.count {
            pos += 1
        }
        return tok
    }

    mutating func skipNewlines() {
        while peek().kind == .newline {
            bump()
        }
    }

    mutating func skipStmtSeparators() {
        while peek().kind == .newline || peek().kind == .semi {
            bump()
        }
    }

    mutating func expectIdent(_ context: String) throws(Diagnostic) -> (String, Span) {
        let tok = peek()
        if case .ident(let s) = tok.kind {
            bump()
            return (s, tok.span)
        }
        throw Diagnostic(message: "expected \(context), found \(tok.kind)", span: tok.span)
    }

    @discardableResult
    mutating func expect(_ expected: TokenKind) throws(Diagnostic) -> Span {
        let tok = peek()
        if tok.kind == expected {
            bump()
            return tok.span
        }
        throw Diagnostic(message: "expected \(expected), found \(tok.kind)", span: tok.span)
    }

    mutating func expectStmtEnd(or blockEnd: TokenKind) throws(Diagnostic) {
        if peek().kind == blockEnd {
            return
        }
        switch peek().kind {
        case .newline, .semi, .eof:
            skipStmtSeparators()
        default:
            let tok = peek()
            throw Diagnostic(message: "unexpected \(tok.kind) after statement", span: tok.span)
        }
    }

    mutating func parseProgram() throws(Diagnostic) -> [Stmt] {
        var stmts: [Stmt] = []
        skipStmtSeparators()
        while peek().kind != .eof {
            stmts.append(try parseStmt())
            try expectStmtEnd(or: .eof)
        }
        return stmts
    }

    mutating func parseStmtsUntil(_ close: TokenKind, openSpan: Span) throws(Diagnostic) -> [Stmt] {
        var stmts: [Stmt] = []
        skipStmtSeparators()
        while peek().kind != close {
            if peek().kind == .eof {
                throw Diagnostic(message: "unclosed block (expected \(close))", span: openSpan)
            }
            stmts.append(try parseStmt())
            try expectStmtEnd(or: close)
        }
        try expect(close)
        return stmts
    }

    mutating func parseStmt() throws(Diagnostic) -> Stmt {
        let tok = peek()
        switch tok.kind {
        case .use:
            let span = bump().span
            skipNewlines()
            let (path, _) = try expectIdent("file path after `use` (e.g. `use \"policy.th\"`)")
            return .use(path: path, span: span)

        case .symmetric, .transitive:
            let kind: RelTrait = tok.kind == .symmetric ? .symmetric : .transitive
            let span = bump().span
            skipNewlines()
            let targets: [String]
            if peek().kind == .lBrace {
                targets = try parseBraceIdentList()
            }
            else {
                var list: [String] = []
                let (first, _) = try expectIdent("action name after relational trait")
                list.append(first)
                while peek().kind == .comma {
                    bump()
                    skipNewlines()
                    let (nxt, _) = try expectIdent("action name after `,`")
                    list.append(nxt)
                }
                targets = list
            }
            return .traitDecl(kind: kind, targets: targets, span: span)

        case .without:
            return try parseWithoutStmt()
        case .given:
            return try parseGivenStmt()
        case .solve:
            return try parseSolveStmt()
        case .lBracket:
            return try parseOrderedGroup()
        case .lBrace:
            return try parseSetGroup()

        case .question, .check:
            let span = bump().span
            skipNewlines()
            return .check(expr: try parseExpr(), span: span)

        case .explain:
            let span = bump().span
            skipNewlines()
            return .explain(expr: try parseExpr(), span: span)

        case .assert:
            let span = bump().span
            skipNewlines()
            return .assert(expr: try parseExpr(), span: span)

        case .find:
            return .find(try parseFindQuery())

        case .possible:
            let span = bump().span
            skipNewlines()
            let (target, _) = try expectIdent("concept or variable name after `possible`")
            return .possible(target: target, span: span)

        case .ident:
            return try parseIdentLedStmt()

        default:
            throw Diagnostic(
                message: "expected a declaration, rule, or query, found \(tok.kind)",
                span: tok.span
            )
        }
    }

    mutating func parseWithoutStmt() throws(Diagnostic) -> Stmt {
        let span = try expect(.without)
        skipNewlines()
        let (name, _) = try expectIdent("variable or action name after `without`")
        switch peek().kind {
        case .leftArrow:
            bump()
            skipNewlines()
            let rhs = try parseFactRHS()
            return .without(target: .fact(name: name, rhs: rhs), span: span)

        case .colon:
            bump()
            skipNewlines()
            let slots = try parseActionSlots()
            return .without(target: .actionFact(name: name, argSets: slots.map(\.0)), span: span)

        default:
            throw Diagnostic(
                message: "expected `<-` or `:` after `without \(name)`, found \(peek().kind)",
                span: peek().span
            ).withHint(
                "retract a label with `without \(name) <- label` or an action fact with `without \(name): a -> b`"
            )
        }
    }

    mutating func parseGivenStmt() throws(Diagnostic) -> Stmt {
        let span = try expect(.given)
        skipNewlines()
        if peek().kind == .lBrace {
            let openSpan = try expect(.lBrace)
            let body = try parseStmtsUntil(.rBrace, openSpan: openSpan)
            if body.isEmpty {
                throw Diagnostic(message: "`given { ... }` block cannot be empty", span: span)
            }
            return .given(body: body, span: span)
        }
        else {
            let header = try parseStmt()
            skipStmtSeparators()
            let openSpan = try expect(.lBrace)
            var body = [header]
            body.append(contentsOf: try parseStmtsUntil(.rBrace, openSpan: openSpan))
            return .given(body: body, span: span)
        }
    }

    mutating func parseSolveStmt() throws(Diagnostic) -> Stmt {
        let span = try expect(.solve)
        skipNewlines()
        let (action, _) = try expectIdent("relation name after `solve`")
        try expect(.colon)
        skipNewlines()
        let (domain, _) = try expectIdent("source domain before `->` in `solve`")
        skipNewlines()
        try expect(.rightArrow)
        skipNewlines()
        let distinctTarget: Bool
        if peek().kind == .distinct {
            bump()
            skipNewlines()
            distinctTarget = true
        }
        else {
            distinctTarget = false
        }
        let (codomain, _) = try expectIdent("target domain after `->` in `solve`")

        let condition: Expr?
        if peekNonNewline().token.kind == .whereKw {
            skipNewlines()
            bump()
            skipNewlines()
            condition = try parseExpr()
        }
        else {
            condition = nil
        }

        return .solve(
            SolveQuery(
                action: action,
                domain: domain,
                codomain: codomain,
                distinctTarget: distinctTarget,
                condition: condition,
                span: span
            )
        )
    }

    mutating func parseIdentLedStmt() throws(Diagnostic) -> Stmt {
        let (name, span) = try expectIdent("identifier")

        switch peek().kind {
        case .newline, .semi, .rBrace, .eof:
            return .dataDecl(name: name, span: span)
        case .leftArrow:
            bump()
            skipNewlines()
            return .fact(name: name, rhs: try parseFactRHS(), span: span)
        case .assign:
            bump()
            skipNewlines()
            return try parseAssignRHS(name: name, span: span)
        case .colon:
            bump()
            skipNewlines()
            return try parseActionStmt(name: name, span: span)
        default:
            let tok = peek()
            throw Diagnostic(
                message:
                    "unexpected \(tok.kind) after `\(name)` (expected `<-`, `=`, `:`, or end of line)",
                span: tok.span
            )
        }
    }

    mutating func parseFactRHS() throws(Diagnostic) -> FactRHS {
        if peek().kind == .lBrace {
            return .labels(try parseBraceIdentList())
        }
        let (first, _) = try expectIdent("data or variable name after `<-`")
        if peekNonNewline().token.kind == .plus {
            var parts = [first]
            while peekNonNewline().token.kind == .plus {
                skipNewlines()
                bump()
                skipNewlines()
                let (p, _) = try expectIdent("component name after `+`")
                parts.append(p)
            }
            return .composite(parts)
        }
        return .single(first)
    }

    mutating func parseBraceIdentList() throws(Diagnostic) -> [String] {
        let openSpan = try expect(.lBrace)
        skipNewlines()
        var items: [String] = []
        while peek().kind != .rBrace {
            if peek().kind == .eof {
                throw Diagnostic(message: "unclosed `{`", span: openSpan)
            }
            let (item, _) = try expectIdent("element name inside `{ ... }`")
            items.append(item)
            skipNewlines()
            if peek().kind == .comma {
                bump()
                skipNewlines()
            }
        }
        try expect(.rBrace)
        if items.isEmpty {
            throw Diagnostic(message: "set collection `{ ... }` cannot be empty", span: openSpan)
        }
        return items
    }

    mutating func parseGroupItems(close: TokenKind, openSpan: Span) throws(Diagnostic) -> [GroupItem] {
        skipNewlines()
        var items: [GroupItem] = []
        while peek().kind != close {
            if peek().kind == .eof {
                throw Diagnostic(message: "unclosed collection (expected \(close))", span: openSpan)
            }
            let (name, itemSpan) = try expectIdent("variable name in collection")
            let rhs: FactRHS?
            if peek().kind == .leftArrow {
                bump()
                skipNewlines()
                rhs = try parseFactRHS()
            }
            else {
                rhs = nil
            }
            items.append(GroupItem(name: name, rhs: rhs, span: itemSpan))

            if peek().kind == .comma {
                bump()
                skipNewlines()
            }
            else if peek().kind == .newline {
                skipNewlines()
            }
            else if peek().kind != close {
                let tok = peek()
                throw Diagnostic(
                    message: "expected `,` or \(close) in collection, found \(tok.kind)",
                    span: tok.span
                )
            }
        }
        try expect(close)
        if items.isEmpty {
            throw Diagnostic(message: "collection cannot be empty", span: openSpan)
        }
        return items
    }

    mutating func parseOrderedGroup() throws(Diagnostic) -> Stmt {
        let span = try expect(.lBracket)
        let items = try parseGroupItems(close: .rBracket, openSpan: span)
        let sharedRHS: FactRHS?
        if peek().kind == .leftArrow {
            bump()
            skipNewlines()
            sharedRHS = try parseFactRHS()
        }
        else {
            sharedRHS = nil
        }
        return .orderedGroup(items: items, sharedRHS: sharedRHS, span: span)
    }

    mutating func parseSetGroup() throws(Diagnostic) -> Stmt {
        let span = try expect(.lBrace)
        let items = try parseGroupItems(close: .rBrace, openSpan: span)
        let sharedRHS: FactRHS?
        if peek().kind == .leftArrow {
            bump()
            skipNewlines()
            sharedRHS = try parseFactRHS()
        }
        else {
            sharedRHS = nil
        }
        if sharedRHS == nil && items.allSatisfy({ $0.rhs == nil }) {
            throw Diagnostic(message: "standalone `{ ... }` set has no target or name", span: span)
                .withHint(
                    "assign a label with `{ a, b } <- label` or name the set with `group = { a, b }`"
                )
        }
        return .setGroup(items: items, sharedRHS: sharedRHS, span: span)
    }

    func isComposeRuleStart() -> Bool {
        switch peek().kind {
        case .distinct:
            if case .ident = peek(1).kind { return true }
            return false
        case .ident:
            var off = 1
            while peek(off).kind == .newline {
                off += 1
            }
            return peek(off).kind == .plus
        default:
            return false
        }
    }

    func isSetExprRHS() -> Bool {
        if peek().kind == .lBrace { return true }
        var off = 0
        var parenDepth = 0
        var braceDepth = 0
        while true {
            let kind = peek(off).kind
            switch kind {
            case .eof:
                return false
            case .contradicts:
                off += 1
                while peek(off).kind == .newline { off += 1 }
                if peek(off).kind == .lBrace {
                    var cDepth = 1
                    off += 1
                    while cDepth > 0 && peek(off).kind != .eof {
                        switch peek(off).kind {
                        case .lBrace: cDepth += 1
                        case .rBrace: cDepth -= 1
                        default: break
                        }
                        off += 1
                    }
                }
                continue
            case .lParen:
                parenDepth += 1
            case .rParen:
                parenDepth = max(0, parenDepth - 1)
            case .lBrace:
                braceDepth += 1
            case .rBrace:
                if braceDepth == 0 { return false }
                braceDepth -= 1
            case .pipe, .amp, .backslash:
                return true
            case .semi where parenDepth == 0 && braceDepth == 0:
                return false
            case .newline where parenDepth == 0 && braceDepth == 0:
                var nlOff = off + 1
                while peek(nlOff).kind == .newline { nlOff += 1 }
                switch peek(nlOff).kind {
                case .pipe, .amp, .backslash:
                    return true
                case .and, .or, .xor, .fatArrow:
                    break
                default:
                    return false
                }
            default:
                break
            }
            off += 1
        }
    }

    mutating func parseAssignRHS(name: String, span: Span) throws(Diagnostic) -> Stmt {
        if peek().kind == .find {
            return .queryAssign(name: name, query: try parseFindQuery(), span: span)
        }

        if isComposeRuleStart() {
            var parts: [ComposePart] = []
            while true {
                let distinct: Bool
                if peek().kind == .distinct {
                    bump()
                    skipNewlines()
                    distinct = true
                }
                else {
                    distinct = false
                }
                let (label, _) = try expectIdent("component type in `+` composition rule")
                parts.append(ComposePart(label: label, distinct: distinct))

                if peekNonNewline().token.kind == .plus {
                    skipNewlines()
                    bump()
                    skipNewlines()
                }
                else {
                    break
                }
            }
            if parts.count < 2 {
                throw Diagnostic(
                    message: "composition rule requires at least two `+`-separated parts",
                    span: span
                )
            }
            return .composeRule(name: name, parts: parts, span: span)
        }

        if isSetExprRHS() {
            return .namedSet(name: name, expr: try parseSetExpr(), span: span)
        }

        return .conceptRule(name: name, expr: try parseExpr(), span: span)
    }

    // MARK: - Set Algebra Parser (`|`, `\`, `&`)

    mutating func parseSetExpr() throws(Diagnostic) -> SetExpr {
        var left = try parseSetIntersect()
        while peekNonNewline().token.kind == .pipe || peekNonNewline().token.kind == .backslash {
            skipNewlines()
            let tok = bump()
            let op: SetOp = tok.kind == .pipe ? .union : .diff
            skipNewlines()
            let right = try parseSetIntersect()
            left = .binary(op: op, left: left, right: right, span: tok.span)
        }
        return left
    }

    mutating func parseSetIntersect() throws(Diagnostic) -> SetExpr {
        var left = try parseSetPrimary()
        while peekNonNewline().token.kind == .amp {
            skipNewlines()
            let span = bump().span
            skipNewlines()
            let right = try parseSetPrimary()
            left = .binary(op: .intersect, left: left, right: right, span: span)
        }
        return left
    }

    mutating func parseSetPrimary() throws(Diagnostic) -> SetExpr {
        switch peek().kind {
        case .lBrace:
            let s = peek().span
            return .literal(try parseBraceIdentList(), s)
        case .lParen:
            bump()
            skipNewlines()
            let inner = try parseSetExpr()
            skipNewlines()
            try expect(.rParen)
            return inner
        default:
            let (name, span) = try expectIdent("set name, label, or `{ ... }` in set expression")
            return .ref(name, span)
        }
    }

    mutating func parseActionSlots() throws(Diagnostic) -> [([String], Span)] {
        var slots: [([String], Span)] = []
        while true {
            let slotSpan = peek().span
            if peek().kind == .lBrace {
                slots.append((try parseBraceIdentList(), slotSpan))
            }
            else {
                let (ident, s) = try expectIdent("parameter or entity name after `:` / `->`")
                slots.append(([ident], s))
            }
            if peekNonNewline().token.kind == .rightArrow {
                skipNewlines()
                bump()
                skipNewlines()
            }
            else {
                break
            }
        }
        return slots
    }

    mutating func parseActionStmt(name: String, span: Span) throws(Diagnostic) -> Stmt {
        let slots = try parseActionSlots()

        if peekNonNewline().token.kind == .assign {
            skipNewlines()
            bump()
            skipNewlines()
            var params: [String] = []
            for (items, s) in slots {
                guard items.count == 1, let single = items.first
                else {
                    throw Diagnostic(
                        message:
                            "action rule parameters must be single identifiers, not `{ ... }` sets",
                        span: s
                    )
                }
                params.append(single)
            }
            return .actionRule(name: name, params: params, body: try parseExpr(), span: span)
        }
        else {
            return .actionFact(name: name, argSets: slots.map(\.0), span: span)
        }
    }

    mutating func parseFindQuery() throws(Diagnostic) -> FindQuery {
        let span = try expect(.find)
        skipNewlines()

        var vars: [VarSpec] = []
        while true {
            let (varName, _) = try expectIdent("query variable name after `find`")
            let nextKind = peekNonNewline().token.kind
            let domain: String?
            if nextKind == .inKw || nextKind == .from {
                skipNewlines()
                bump()
                skipNewlines()
                let (dom, _) = try expectIdent("domain or collection name after `in`")
                domain = dom
            }
            else {
                domain = nil
            }
            vars.append(VarSpec(name: varName, domain: domain))

            if peek().kind == .comma {
                bump()
                skipNewlines()
            }
            else {
                break
            }
        }

        // Propagate shared trailing domain in `find A, B in staff` to preceding bare variables
        var currentShared: String?
        for idx in vars.indices.reversed() {
            if let dom = vars[idx].domain {
                currentShared = dom
            }
            else if let shared = currentShared {
                vars[idx].domain = shared
            }
        }

        let condition: Expr?
        if peekNonNewline().token.kind == .whereKw {
            skipNewlines()
            bump()
            skipNewlines()
            condition = try parseExpr()
        }
        else {
            condition = nil
        }

        return FindQuery(vars: vars, condition: condition, span: span)
    }

    // MARK: - Expression Parser (Precedence Climbing)

    mutating func parseExpr() throws(Diagnostic) -> Expr {
        try parseQuantifier()
    }

    mutating func parseQuantifier() throws(Diagnostic) -> Expr {
        switch peek().kind {
        case .all, .any, .no, .one:
            let tok = bump()
            let kind: QuantKind =
                switch tok.kind {
                case .all: .all
                case .any: .any
                case .no: .no
                default: .one
                }
            skipNewlines()
            let (variable, _) = try expectIdent("variable name after quantifier")
            let domain: String?
            if peek().kind == .inKw || peek().kind == .from {
                bump()
                skipNewlines()
                let (d, _) = try expectIdent("domain name after `in`")
                domain = d
            }
            else {
                domain = nil
            }
            try expect(.colon)
            skipNewlines()
            let body = try parseExpr()
            return .quantifier(
                kind: kind,
                variable: variable,
                domain: domain,
                body: body,
                span: tok.span
            )
        default:
            return try parseImplies()
        }
    }

    mutating func parseImplies() throws(Diagnostic) -> Expr {
        let left = try parseOr()
        if peekNonNewline().token.kind == .fatArrow {
            skipNewlines()
            let span = bump().span
            skipNewlines()
            let right = try parseExpr()
            return .binary(op: .implies, left: left, right: right, span: span)
        }
        return left
    }

    mutating func parseOr() throws(Diagnostic) -> Expr {
        var left = try parseAnd()
        while peekNonNewline().token.kind == .or || peekNonNewline().token.kind == .xor {
            skipNewlines()
            let tok = bump()
            let op: LogicOp = tok.kind == .or ? .or : .xor
            skipNewlines()
            let right = try parseAnd()
            left = .binary(op: op, left: left, right: right, span: tok.span)
        }
        return left
    }

    mutating func parseAnd() throws(Diagnostic) -> Expr {
        var left = try parseNot()
        while peekNonNewline().token.kind == .and {
            skipNewlines()
            let span = bump().span
            skipNewlines()
            let right = try parseNot()
            left = .binary(op: .and, left: left, right: right, span: span)
        }
        return left
    }

    mutating func parseNot() throws(Diagnostic) -> Expr {
        if peek().kind == .not {
            let span = bump().span
            skipNewlines()
            return .not(try parseNot(), span)
        }
        return try parsePrimary()
    }

    mutating func parsePrimary() throws(Diagnostic) -> Expr {
        let tok = peek()
        switch tok.kind {
        case .lParen:
            bump()
            skipNewlines()
            let inner = try parseExpr()
            skipNewlines()
            try expect(.rParen)
            return inner

        case .contradicts:
            let span = bump().span
            skipNewlines()
            let openSpan = try expect(.lBrace)
            let stmts = try parseStmtsUntil(.rBrace, openSpan: openSpan)
            if stmts.isEmpty {
                throw Diagnostic(
                    message: "`contradicts { ... }` block cannot be empty",
                    span: span
                )
            }
            return .contradicts(stmts: stmts, span: span)

        case .distinct:
            let span = bump().span
            try expect(.lParen)
            skipNewlines()
            var args: [String] = []
            while peek().kind != .rParen {
                let (arg, _) = try expectIdent("argument inside `distinct(...)`")
                args.append(arg)
                skipNewlines()
                if peek().kind == .comma {
                    bump()
                    skipNewlines()
                }
                else {
                    break
                }
            }
            try expect(.rParen)
            if args.count < 2 {
                throw Diagnostic(
                    message: "`distinct(...)` requires at least 2 arguments",
                    span: span
                )
            }
            return .distinct(args: args, span: span)

        case .lt, .gt, .ltEq, .gtEq:
            let op: CmpOp =
                switch tok.kind {
                case .lt: .lt
                case .gt: .gt
                case .ltEq: .ltEq
                default: .gtEq
                }
            bump()
            skipNewlines()
            let (right, _) = try expectIdent("variable or data name after ordering operator")
            return .subjectOrder(op: op, right: right, span: tok.span)

        case .ident(let first):
            bump()
            let span = tok.span

            // 1. Action arrow call: `manages: A -> B`
            if peek().kind == .colon {
                bump()
                skipNewlines()
                var args: [String] = []
                let (a0, _) = try expectIdent("argument after `:`")
                args.append(a0)
                while peek().kind == .rightArrow {
                    bump()
                    skipNewlines()
                    let (ai, _) = try expectIdent("argument after `->`")
                    args.append(ai)
                }
                return .actionCall(name: first, args: args, span: span)
            }

            // 2. Action paren call: `manages(A, B)`
            if peek().kind == .lParen {
                bump()
                skipNewlines()
                var args: [String] = []
                while peek().kind != .rParen {
                    let (ai, _) = try expectIdent("argument in action call")
                    args.append(ai)
                    skipNewlines()
                    if peek().kind == .comma {
                        bump()
                        skipNewlines()
                    }
                    else {
                        break
                    }
                }
                try expect(.rParen)
                if args.isEmpty {
                    throw Diagnostic(
                        message: "action call `\(first)()` requires at least 1 argument",
                        span: span
                    )
                }
                return .actionCall(name: first, args: args, span: span)
            }

            // 3. Comparison operators
            let cmpOp: CmpOp?
            switch peek().kind {
            case .eqEq:
                bump()
                cmpOp = .eq
            case .notEq:
                bump()
                cmpOp = .notEq
            case .lt:
                bump()
                cmpOp = .lt
            case .gt:
                bump()
                cmpOp = .gt
            case .ltEq:
                bump()
                cmpOp = .ltEq
            case .gtEq:
                bump()
                cmpOp = .gtEq
            case .inKw:
                bump()
                cmpOp = .inSet
            case .not where peek(1).kind == .inKw:
                bump()
                bump()
                cmpOp = .notIn
            case .isKw:
                bump()
                if peek().kind == .not {
                    bump()
                    cmpOp = .notEq
                }
                else {
                    cmpOp = .eq
                }
            case .assign:
                throw Diagnostic(
                    message: "unexpected `=` inside logical expression (use `==` for equality)",
                    span: peek().span
                )
            default:
                cmpOp = nil
            }

            if let op = cmpOp {
                skipNewlines()
                let (right, _) = try expectIdent("right-hand side of comparison")
                return .compare(op: op, left: first, right: right, span: span)
            }

            // 4. Bare identifier (e.g. inside `employee = not employer`)
            return .ident(first, span)

        default:
            throw Diagnostic(message: "expected expression, found \(tok.kind)", span: tok.span)
        }
    }
}

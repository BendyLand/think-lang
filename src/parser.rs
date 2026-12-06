use crate::ast::*;
use crate::lexer::{lex, Diagnostic, Token, TokenKind};

pub fn parse_str(source: &str) -> Result<Vec<Stmt>, Diagnostic> {
    let tokens = lex(source)?;
    let mut parser = Parser::new(tokens);
    parser.parse_program()
}

struct Parser {
    tokens: Vec<Token>,
    pos: usize,
}

impl Parser {
    fn new(tokens: Vec<Token>) -> Self {
        Self { tokens, pos: 0 }
    }

    fn peek(&self) -> &Token {
        self.tokens
            .get(self.pos)
            .unwrap_or_else(|| self.tokens.last().unwrap())
    }

    fn peek_n(&self, offset: usize) -> &Token {
        self.tokens
            .get(self.pos + offset)
            .unwrap_or_else(|| self.tokens.last().unwrap())
    }

    /// Peek skipping Newline tokens, returning `(offset, &Token)`.
    fn peek_non_nl(&self) -> (usize, &Token) {
        let mut off = 0;
        while matches!(self.peek_n(off).kind, TokenKind::Newline) {
            off += 1;
        }
        (off, self.peek_n(off))
    }

    fn bump(&mut self) -> Token {
        let tok = self.peek().clone();
        if self.pos + 1 < self.tokens.len() {
            self.pos += 1;
        }
        tok
    }

    fn skip_newlines(&mut self) {
        while matches!(self.peek().kind, TokenKind::Newline) {
            self.bump();
        }
    }

    fn skip_stmt_seps(&mut self) {
        while matches!(self.peek().kind, TokenKind::Newline | TokenKind::Semi) {
            self.bump();
        }
    }

    fn expect_ident(&mut self, context: &str) -> Result<(String, Span), Diagnostic> {
        let tok = self.peek().clone();
        match tok.kind {
            TokenKind::Ident(s) => {
                self.bump();
                Ok((s, tok.span))
            }
            _ => Err(Diagnostic::new(
                format!("expected {context}, found {}", tok.kind),
                tok.span,
            )),
        }
    }

    fn expect(&mut self, expected: &TokenKind) -> Result<Span, Diagnostic> {
        let tok = self.peek().clone();
        if &tok.kind == expected {
            self.bump();
            Ok(tok.span)
        } else {
            Err(Diagnostic::new(
                format!("expected {expected}, found {}", tok.kind),
                tok.span,
            ))
        }
    }

    fn expect_stmt_end_or(&mut self, block_end: &TokenKind) -> Result<(), Diagnostic> {
        if &self.peek().kind == block_end {
            return Ok(());
        }
        match self.peek().kind {
            TokenKind::Newline | TokenKind::Semi | TokenKind::Eof => {
                self.skip_stmt_seps();
                Ok(())
            }
            _ => {
                let tok = self.peek();
                Err(Diagnostic::new(
                    format!("unexpected {} after statement", tok.kind),
                    tok.span,
                ))
            }
        }
    }

    fn parse_program(&mut self) -> Result<Vec<Stmt>, Diagnostic> {
        let mut stmts = Vec::new();
        self.skip_stmt_seps();
        while self.peek().kind != TokenKind::Eof {
            let stmt = self.parse_stmt()?;
            stmts.push(stmt);
            self.expect_stmt_end_or(&TokenKind::Eof)?;
        }
        Ok(stmts)
    }

    fn parse_stmts_until(
        &mut self,
        close: &TokenKind,
        open_span: Span,
    ) -> Result<Vec<Stmt>, Diagnostic> {
        let mut stmts = Vec::new();
        self.skip_stmt_seps();
        while &self.peek().kind != close {
            if self.peek().kind == TokenKind::Eof {
                return Err(Diagnostic::new(
                    format!("unclosed block (expected {close})"),
                    open_span,
                ));
            }
            let stmt = self.parse_stmt()?;
            stmts.push(stmt);
            self.expect_stmt_end_or(close)?;
        }
        self.expect(close)?;
        Ok(stmts)
    }

    fn parse_stmt(&mut self) -> Result<Stmt, Diagnostic> {
        let tok = self.peek().clone();
        match &tok.kind {
            TokenKind::Use => {
                let span = self.bump().span;
                self.skip_newlines();
                let (path, _) = self.expect_ident("file path after `use` (e.g. `use \"policy.th\"`)")?;
                Ok(Stmt::Use { path, span })
            }
            TokenKind::Symmetric | TokenKind::Transitive => {
                let kind = match tok.kind {
                    TokenKind::Symmetric => RelTrait::Symmetric,
                    _ => RelTrait::Transitive,
                };
                let span = self.bump().span;
                self.skip_newlines();
                let targets = if self.peek().kind == TokenKind::LBrace {
                    self.parse_brace_ident_list()?
                } else {
                    let mut list = Vec::new();
                    let (first, _) = self.expect_ident("action name after relational trait")?;
                    list.push(first);
                    while self.peek().kind == TokenKind::Comma {
                        self.bump();
                        self.skip_newlines();
                        let (nxt, _) = self.expect_ident("action name after `,`")?;
                        list.push(nxt);
                    }
                    list
                };
                Ok(Stmt::TraitDecl {
                    kind,
                    targets,
                    span,
                })
            }
            TokenKind::Without => self.parse_without_stmt(),
            TokenKind::Given => self.parse_given_stmt(),
            TokenKind::Solve => self.parse_solve_stmt(),
            TokenKind::LBracket => self.parse_ordered_group(),
            TokenKind::LBrace => self.parse_set_group(),
            TokenKind::Question | TokenKind::Check => {
                let span = self.bump().span;
                self.skip_newlines();
                let expr = self.parse_expr()?;
                Ok(Stmt::Check { expr, span })
            }
            TokenKind::Explain => {
                let span = self.bump().span;
                self.skip_newlines();
                let expr = self.parse_expr()?;
                Ok(Stmt::Explain { expr, span })
            }
            TokenKind::Assert => {
                let span = self.bump().span;
                self.skip_newlines();
                let expr = self.parse_expr()?;
                Ok(Stmt::Assert { expr, span })
            }
            TokenKind::Find => {
                let q = self.parse_find_query()?;
                Ok(Stmt::Find(q))
            }
            TokenKind::Possible => {
                let span = self.bump().span;
                self.skip_newlines();
                let (target, _) = self.expect_ident("concept or variable name after `possible`")?;
                Ok(Stmt::Possible { target, span })
            }
            TokenKind::Ident(_) => self.parse_ident_led_stmt(),
            _ => Err(Diagnostic::new(
                format!("expected a declaration, rule, or query, found {}", tok.kind),
                tok.span,
            )),
        }
    }

    fn parse_without_stmt(&mut self) -> Result<Stmt, Diagnostic> {
        let span = self.expect(&TokenKind::Without)?;
        self.skip_newlines();
        let (name, _) = self.expect_ident("variable or action name after `without`")?;
        match &self.peek().kind {
            TokenKind::LeftArrow => {
                self.bump();
                self.skip_newlines();
                let rhs = self.parse_fact_rhs()?;
                Ok(Stmt::Without {
                    target: RetractTarget::Fact { name, rhs },
                    span,
                })
            }
            TokenKind::Colon => {
                self.bump();
                self.skip_newlines();
                let slots = self.parse_action_slots()?;
                let arg_sets = slots.into_iter().map(|(items, _)| items).collect();
                Ok(Stmt::Without {
                    target: RetractTarget::ActionFact { name, arg_sets },
                    span,
                })
            }
            _ => Err(Diagnostic::new(
                format!(
                    "expected `<-` or `:` after `without {name}`, found {}",
                    self.peek().kind
                ),
                self.peek().span,
            )
            .with_hint(format!(
                "retract a label with `without {name} <- label` or an action fact with `without {name}: a -> b`"
            ))),
        }
    }

    fn parse_given_stmt(&mut self) -> Result<Stmt, Diagnostic> {
        let span = self.expect(&TokenKind::Given)?;
        self.skip_newlines();
        if self.peek().kind == TokenKind::LBrace {
            let open_span = self.expect(&TokenKind::LBrace)?;
            let body = self.parse_stmts_until(&TokenKind::RBrace, open_span)?;
            if body.is_empty() {
                return Err(Diagnostic::new(
                    "`given { ... }` block cannot be empty",
                    span,
                ));
            }
            Ok(Stmt::Given { body, span })
        } else {
            // Shorthand header assumption followed by `{ ... }`: `given alice <- manager { ? ... }`
            let header = self.parse_stmt()?;
            self.skip_stmt_seps();
            let open_span = self.expect(&TokenKind::LBrace)?;
            let mut body = vec![header];
            let rest = self.parse_stmts_until(&TokenKind::RBrace, open_span)?;
            body.extend(rest);
            Ok(Stmt::Given { body, span })
        }
    }

    fn parse_solve_stmt(&mut self) -> Result<Stmt, Diagnostic> {
        let span = self.expect(&TokenKind::Solve)?;
        self.skip_newlines();
        let (action, _) = self.expect_ident("relation name after `solve`")?;
        self.expect(&TokenKind::Colon)?;
        self.skip_newlines();
        let (domain, _) = self.expect_ident("source domain before `->` in `solve`")?;
        self.skip_newlines();
        self.expect(&TokenKind::RightArrow)?;
        self.skip_newlines();
        let distinct_target = if self.peek().kind == TokenKind::Distinct {
            self.bump();
            self.skip_newlines();
            true
        } else {
            false
        };
        let (codomain, _) = self.expect_ident("target domain after `->` in `solve`")?;

        let condition = if self.peek_non_nl().1.kind == TokenKind::Where {
            self.skip_newlines();
            self.bump(); // `where`
            self.skip_newlines();
            Some(self.parse_expr()?)
        } else {
            None
        };

        Ok(Stmt::Solve(SolveQuery {
            action,
            domain,
            codomain,
            distinct_target,
            condition,
            span,
        }))
    }

    fn parse_ident_led_stmt(&mut self) -> Result<Stmt, Diagnostic> {
        let (name, span) = self.expect_ident("identifier")?;

        match &self.peek().kind {
            TokenKind::Newline | TokenKind::Semi | TokenKind::RBrace | TokenKind::Eof => {
                Ok(Stmt::DataDecl { name, span })
            }
            TokenKind::LeftArrow => {
                self.bump();
                self.skip_newlines();
                let rhs = self.parse_fact_rhs()?;
                Ok(Stmt::Fact { name, rhs, span })
            }
            TokenKind::Assign => {
                self.bump();
                self.skip_newlines();
                self.parse_assign_rhs(name, span)
            }
            TokenKind::Colon => {
                self.bump();
                self.skip_newlines();
                self.parse_action_stmt(name, span)
            }
            _ => {
                let tok = self.peek();
                Err(Diagnostic::new(
                    format!(
                        "unexpected {} after `{name}` (expected `<-`, `=`, `:`, or end of line)",
                        tok.kind
                    ),
                    tok.span,
                ))
            }
        }
    }

    fn parse_fact_rhs(&mut self) -> Result<FactRhs, Diagnostic> {
        if self.peek().kind == TokenKind::LBrace {
            let labels = self.parse_brace_ident_list()?;
            return Ok(FactRhs::Labels(labels));
        }

        let (first, _) = self.expect_ident("data or variable name after `<-`")?;
        let (_, next) = self.peek_non_nl();
        if next.kind == TokenKind::Plus {
            let mut parts = vec![first];
            while self.peek_non_nl().1.kind == TokenKind::Plus {
                self.skip_newlines();
                self.bump(); // `+`
                self.skip_newlines();
                let (p, _) = self.expect_ident("component name after `+`")?;
                parts.push(p);
            }
            Ok(FactRhs::Composite(parts))
        } else {
            Ok(FactRhs::Single(first))
        }
    }

    fn parse_brace_ident_list(&mut self) -> Result<Vec<String>, Diagnostic> {
        let open_span = self.expect(&TokenKind::LBrace)?;
        self.skip_newlines();
        let mut items = Vec::new();
        while self.peek().kind != TokenKind::RBrace {
            if self.peek().kind == TokenKind::Eof {
                return Err(Diagnostic::new("unclosed `{`", open_span));
            }
            let (item, _) = self.expect_ident("element name inside `{ ... }`")?;
            items.push(item);
            self.skip_newlines();
            if self.peek().kind == TokenKind::Comma {
                self.bump();
                self.skip_newlines();
            }
        }
        self.expect(&TokenKind::RBrace)?;
        if items.is_empty() {
            return Err(Diagnostic::new(
                "set collection `{ ... }` cannot be empty",
                open_span,
            ));
        }
        Ok(items)
    }

    fn parse_group_items(
        &mut self,
        close: &TokenKind,
        open_span: Span,
    ) -> Result<Vec<GroupItem>, Diagnostic> {
        self.skip_newlines();
        let mut items = Vec::new();
        while &self.peek().kind != close {
            if self.peek().kind == TokenKind::Eof {
                return Err(Diagnostic::new(
                    format!("unclosed collection (expected {close})"),
                    open_span,
                ));
            }
            let (name, item_span) = self.expect_ident("variable name in collection")?;
            let rhs = if self.peek().kind == TokenKind::LeftArrow {
                self.bump();
                self.skip_newlines();
                Some(self.parse_fact_rhs()?)
            } else {
                None
            };
            items.push(GroupItem {
                name,
                rhs,
                span: item_span,
            });

            if self.peek().kind == TokenKind::Comma {
                self.bump();
                self.skip_newlines();
            } else if self.peek().kind == TokenKind::Newline {
                self.skip_newlines();
            } else if &self.peek().kind != close {
                let tok = self.peek();
                return Err(Diagnostic::new(
                    format!("expected `,` or {close} in collection, found {}", tok.kind),
                    tok.span,
                ));
            }
        }
        self.expect(close)?;
        if items.is_empty() {
            return Err(Diagnostic::new("collection cannot be empty", open_span));
        }
        Ok(items)
    }

    fn parse_ordered_group(&mut self) -> Result<Stmt, Diagnostic> {
        let span = self.expect(&TokenKind::LBracket)?;
        let items = self.parse_group_items(&TokenKind::RBracket, span)?;
        let shared_rhs = if self.peek().kind == TokenKind::LeftArrow {
            self.bump();
            self.skip_newlines();
            Some(self.parse_fact_rhs()?)
        } else {
            None
        };
        Ok(Stmt::OrderedGroup {
            items,
            shared_rhs,
            span,
        })
    }

    fn parse_set_group(&mut self) -> Result<Stmt, Diagnostic> {
        let span = self.expect(&TokenKind::LBrace)?;
        let items = self.parse_group_items(&TokenKind::RBrace, span)?;
        let shared_rhs = if self.peek().kind == TokenKind::LeftArrow {
            self.bump();
            self.skip_newlines();
            Some(self.parse_fact_rhs()?)
        } else {
            None
        };
        if shared_rhs.is_none() && items.iter().all(|i| i.rhs.is_none()) {
            return Err(
                Diagnostic::new("standalone `{ ... }` set has no target or name", span).with_hint(
                    "assign a label with `{ a, b } <- label` or name the set with `group = { a, b }`",
                ),
            );
        }
        Ok(Stmt::SetGroup {
            items,
            shared_rhs,
            span,
        })
    }

    fn is_compose_rule_start(&self) -> bool {
        match &self.peek().kind {
            TokenKind::Distinct => {
                // `distinct parent + ...` (vs `distinct(A, B)`)
                matches!(self.peek_n(1).kind, TokenKind::Ident(_))
            }
            TokenKind::Ident(_) => {
                // `parent + ...`
                let mut off = 1;
                while matches!(self.peek_n(off).kind, TokenKind::Newline) {
                    off += 1;
                }
                matches!(self.peek_n(off).kind, TokenKind::Plus)
            }
            _ => false,
        }
    }

    fn is_set_expr_rhs(&self) -> bool {
        if self.peek().kind == TokenKind::LBrace {
            return true;
        }
        let mut off = 0;
        let mut paren_depth: i32 = 0;
        let mut brace_depth: i32 = 0;
        loop {
            let kind = &self.peek_n(off).kind;
            match kind {
                TokenKind::Eof => break,
                TokenKind::Contradicts => {
                    // Skip `contradicts { ... }` block so its braces aren't mistaken for set literals
                    off += 1;
                    while matches!(self.peek_n(off).kind, TokenKind::Newline) {
                        off += 1;
                    }
                    if self.peek_n(off).kind == TokenKind::LBrace {
                        let mut c_depth = 1i32;
                        off += 1;
                        while c_depth > 0 && self.peek_n(off).kind != TokenKind::Eof {
                            match self.peek_n(off).kind {
                                TokenKind::LBrace => c_depth += 1,
                                TokenKind::RBrace => c_depth -= 1,
                                _ => {}
                            }
                            off += 1;
                        }
                    }
                    continue;
                }
                TokenKind::LParen => paren_depth += 1,
                TokenKind::RParen => paren_depth = (paren_depth - 1).max(0),
                TokenKind::LBrace => brace_depth += 1,
                TokenKind::RBrace => {
                    if brace_depth == 0 {
                        break;
                    }
                    brace_depth -= 1;
                }
                TokenKind::Pipe | TokenKind::Amp | TokenKind::Backslash => return true,
                TokenKind::Semi if paren_depth == 0 && brace_depth == 0 => break,
                TokenKind::Newline if paren_depth == 0 && brace_depth == 0 => {
                    let mut nl_off = off + 1;
                    while matches!(self.peek_n(nl_off).kind, TokenKind::Newline) {
                        nl_off += 1;
                    }
                    if matches!(
                        self.peek_n(nl_off).kind,
                        TokenKind::Pipe | TokenKind::Amp | TokenKind::Backslash
                    ) {
                        return true;
                    }
                    if !matches!(
                        self.peek_n(nl_off).kind,
                        TokenKind::And | TokenKind::Or | TokenKind::Xor | TokenKind::FatArrow
                    ) {
                        break;
                    }
                }
                _ => {}
            }
            off += 1;
        }
        false
    }

    fn parse_assign_rhs(&mut self, name: String, span: Span) -> Result<Stmt, Diagnostic> {
        if self.peek().kind == TokenKind::Find {
            let query = self.parse_find_query()?;
            return Ok(Stmt::QueryAssign { name, query, span });
        }

        if self.is_compose_rule_start() {
            let mut parts = Vec::new();
            loop {
                let distinct = if self.peek().kind == TokenKind::Distinct {
                    self.bump();
                    self.skip_newlines();
                    true
                } else {
                    false
                };
                let (label, _) = self.expect_ident("component type in `+` composition rule")?;
                parts.push(ComposePart { label, distinct });

                if self.peek_non_nl().1.kind == TokenKind::Plus {
                    self.skip_newlines();
                    self.bump(); // `+`
                    self.skip_newlines();
                } else {
                    break;
                }
            }
            if parts.len() < 2 {
                return Err(Diagnostic::new(
                    "composition rule requires at least two `+`-separated parts",
                    span,
                ));
            }
            return Ok(Stmt::ComposeRule { name, parts, span });
        }

        if self.is_set_expr_rhs() {
            let expr = self.parse_set_expr()?;
            return Ok(Stmt::NamedSet { name, expr, span });
        }

        let expr = self.parse_expr()?;
        Ok(Stmt::ConceptRule { name, expr, span })
    }

    // ---- Set Algebra Parser (`|`, `\`, `&`) ----

    fn parse_set_expr(&mut self) -> Result<SetExpr, Diagnostic> {
        let mut left = self.parse_set_intersect()?;
        while matches!(
            self.peek_non_nl().1.kind,
            TokenKind::Pipe | TokenKind::Backslash
        ) {
            self.skip_newlines();
            let tok = self.bump();
            let op = match tok.kind {
                TokenKind::Pipe => SetOp::Union,
                _ => SetOp::Diff,
            };
            self.skip_newlines();
            let right = self.parse_set_intersect()?;
            left = SetExpr::Binary {
                op,
                left: Box::new(left),
                right: Box::new(right),
                span: tok.span,
            };
        }
        Ok(left)
    }

    fn parse_set_intersect(&mut self) -> Result<SetExpr, Diagnostic> {
        let mut left = self.parse_set_primary()?;
        while self.peek_non_nl().1.kind == TokenKind::Amp {
            self.skip_newlines();
            let span = self.bump().span;
            self.skip_newlines();
            let right = self.parse_set_primary()?;
            left = SetExpr::Binary {
                op: SetOp::Intersect,
                left: Box::new(left),
                right: Box::new(right),
                span,
            };
        }
        Ok(left)
    }

    fn parse_set_primary(&mut self) -> Result<SetExpr, Diagnostic> {
        match self.peek().kind {
            TokenKind::LBrace => {
                let s = self.peek().span;
                let members = self.parse_brace_ident_list()?;
                Ok(SetExpr::Literal(members, s))
            }
            TokenKind::LParen => {
                self.bump();
                self.skip_newlines();
                let inner = self.parse_set_expr()?;
                self.skip_newlines();
                self.expect(&TokenKind::RParen)?;
                Ok(inner)
            }
            _ => {
                let (name, span) = self.expect_ident("set name, label, or `{ ... }` in set expression")?;
                Ok(SetExpr::Ref(name, span))
            }
        }
    }

    fn parse_action_slots(&mut self) -> Result<Vec<(Vec<String>, Span)>, Diagnostic> {
        let mut slots: Vec<(Vec<String>, Span)> = Vec::new();
        loop {
            let slot_span = self.peek().span;
            if self.peek().kind == TokenKind::LBrace {
                let items = self.parse_brace_ident_list()?;
                slots.push((items, slot_span));
            } else {
                let (ident, s) = self.expect_ident("parameter or entity name after `:` / `->`")?;
                slots.push((vec![ident], s));
            }

            if self.peek_non_nl().1.kind == TokenKind::RightArrow {
                self.skip_newlines();
                self.bump(); // `->`
                self.skip_newlines();
            } else {
                break;
            }
        }
        Ok(slots)
    }

    fn parse_action_stmt(&mut self, name: String, span: Span) -> Result<Stmt, Diagnostic> {
        let slots = self.parse_action_slots()?;

        if self.peek_non_nl().1.kind == TokenKind::Assign {
            self.skip_newlines();
            self.bump(); // `=`
            self.skip_newlines();
            let mut params = Vec::new();
            for (items, s) in slots {
                if items.len() != 1 {
                    return Err(Diagnostic::new(
                        "action rule parameters must be single identifiers, not `{ ... }` sets",
                        s,
                    ));
                }
                params.push(items.into_iter().next().unwrap());
            }
            let body = self.parse_expr()?;
            Ok(Stmt::ActionRule {
                name,
                params,
                body,
                span,
            })
        } else {
            let arg_sets = slots.into_iter().map(|(items, _)| items).collect();
            Ok(Stmt::ActionFact {
                name,
                arg_sets,
                span,
            })
        }
    }

    fn parse_find_query(&mut self) -> Result<FindQuery, Diagnostic> {
        let span = self.expect(&TokenKind::Find)?;
        self.skip_newlines();

        let mut vars: Vec<VarSpec> = Vec::new();
        loop {
            let (var_name, _) = self.expect_ident("query variable name after `find`")?;
            let domain = if matches!(self.peek_non_nl().1.kind, TokenKind::In | TokenKind::From) {
                self.skip_newlines();
                self.bump(); // `in` / `from`
                self.skip_newlines();
                let (dom, _) = self.expect_ident("domain or collection name after `in`")?;
                Some(dom)
            } else {
                None
            };
            vars.push(VarSpec {
                name: var_name,
                domain,
            });

            if self.peek().kind == TokenKind::Comma {
                self.bump();
                self.skip_newlines();
            } else {
                break;
            }
        }

        // Propagate shared trailing domain in `find A, B in staff` to preceding bare variables
        let mut current_shared: Option<String> = None;
        for v in vars.iter_mut().rev() {
            if v.domain.is_some() {
                current_shared = v.domain.clone();
            } else if let Some(shared) = &current_shared {
                v.domain = Some(shared.clone());
            }
        }

        let condition = if self.peek_non_nl().1.kind == TokenKind::Where {
            self.skip_newlines();
            self.bump(); // `where`
            self.skip_newlines();
            Some(self.parse_expr()?)
        } else {
            None
        };

        Ok(FindQuery {
            vars,
            condition,
            span,
        })
    }

    // ---- Expression Parser (Precedence Climbing) ----

    fn parse_expr(&mut self) -> Result<Expr, Diagnostic> {
        self.parse_quantifier()
    }

    fn parse_quantifier(&mut self) -> Result<Expr, Diagnostic> {
        if matches!(
            self.peek().kind,
            TokenKind::All | TokenKind::Any | TokenKind::No | TokenKind::One
        ) {
            let tok = self.bump();
            let kind = match tok.kind {
                TokenKind::All => QuantKind::All,
                TokenKind::Any => QuantKind::Any,
                TokenKind::No => QuantKind::No,
                _ => QuantKind::One,
            };
            self.skip_newlines();
            let (var, _) = self.expect_ident("variable name after quantifier")?;
            let domain = if matches!(self.peek().kind, TokenKind::In | TokenKind::From) {
                self.bump();
                self.skip_newlines();
                let (d, _) = self.expect_ident("domain name after `in`")?;
                Some(d)
            } else {
                None
            };
            self.expect(&TokenKind::Colon)?;
            self.skip_newlines();
            let body = self.parse_expr()?;
            return Ok(Expr::Quantifier {
                kind,
                var,
                domain,
                body: Box::new(body),
                span: tok.span,
            });
        }
        self.parse_implies()
    }

    fn parse_implies(&mut self) -> Result<Expr, Diagnostic> {
        let left = self.parse_or()?;
        if self.peek_non_nl().1.kind == TokenKind::FatArrow {
            self.skip_newlines();
            let span = self.bump().span;
            self.skip_newlines();
            // Right-associative implication `A => B => C` == `A => (B => C)`, allowing quantifiers on RHS
            let right = self.parse_expr()?;
            return Ok(Expr::Binary {
                op: LogicOp::Implies,
                left: Box::new(left),
                right: Box::new(right),
                span,
            });
        }
        Ok(left)
    }

    fn parse_or(&mut self) -> Result<Expr, Diagnostic> {
        let mut left = self.parse_and()?;
        while matches!(self.peek_non_nl().1.kind, TokenKind::Or | TokenKind::Xor) {
            self.skip_newlines();
            let tok = self.bump();
            let op = match tok.kind {
                TokenKind::Or => LogicOp::Or,
                _ => LogicOp::Xor,
            };
            self.skip_newlines();
            let right = self.parse_and()?;
            left = Expr::Binary {
                op,
                left: Box::new(left),
                right: Box::new(right),
                span: tok.span,
            };
        }
        Ok(left)
    }

    fn parse_and(&mut self) -> Result<Expr, Diagnostic> {
        let mut left = self.parse_not()?;
        while self.peek_non_nl().1.kind == TokenKind::And {
            self.skip_newlines();
            let span = self.bump().span;
            self.skip_newlines();
            let right = self.parse_not()?;
            left = Expr::Binary {
                op: LogicOp::And,
                left: Box::new(left),
                right: Box::new(right),
                span,
            };
        }
        Ok(left)
    }

    fn parse_not(&mut self) -> Result<Expr, Diagnostic> {
        if self.peek().kind == TokenKind::Not {
            let span = self.bump().span;
            self.skip_newlines();
            let inner = self.parse_not()?;
            return Ok(Expr::Not(Box::new(inner), span));
        }
        self.parse_primary()
    }

    fn parse_primary(&mut self) -> Result<Expr, Diagnostic> {
        let tok = self.peek().clone();
        match tok.kind {
            TokenKind::LParen => {
                self.bump();
                self.skip_newlines();
                let inner = self.parse_expr()?;
                self.skip_newlines();
                self.expect(&TokenKind::RParen)?;
                Ok(inner)
            }
            TokenKind::Contradicts => {
                let span = self.bump().span;
                self.skip_newlines();
                let open_span = self.expect(&TokenKind::LBrace)?;
                let stmts = self.parse_stmts_until(&TokenKind::RBrace, open_span)?;
                if stmts.is_empty() {
                    return Err(Diagnostic::new(
                        "`contradicts { ... }` block cannot be empty",
                        span,
                    ));
                }
                Ok(Expr::Contradicts { stmts, span })
            }
            TokenKind::Distinct => {
                let span = self.bump().span;
                self.expect(&TokenKind::LParen)?;
                self.skip_newlines();
                let mut args = Vec::new();
                while self.peek().kind != TokenKind::RParen {
                    let (arg, _) = self.expect_ident("argument inside `distinct(...)`")?;
                    args.push(arg);
                    self.skip_newlines();
                    if self.peek().kind == TokenKind::Comma {
                        self.bump();
                        self.skip_newlines();
                    } else {
                        break;
                    }
                }
                self.expect(&TokenKind::RParen)?;
                if args.len() < 2 {
                    return Err(Diagnostic::new(
                        "`distinct(...)` requires at least 2 arguments",
                        span,
                    ));
                }
                Ok(Expr::Distinct { args, span })
            }
            TokenKind::Lt | TokenKind::Gt | TokenKind::LtEq | TokenKind::GtEq => {
                let op = match tok.kind {
                    TokenKind::Lt => CmpOp::Lt,
                    TokenKind::Gt => CmpOp::Gt,
                    TokenKind::LtEq => CmpOp::LtEq,
                    _ => CmpOp::GtEq,
                };
                self.bump();
                self.skip_newlines();
                let (right, _) = self.expect_ident("variable or data name after ordering operator")?;
                Ok(Expr::SubjectOrder {
                    op,
                    right,
                    span: tok.span,
                })
            }
            TokenKind::Ident(first) => {
                self.bump();
                let span = tok.span;

                // 1. Action arrow call: `manages: A -> B`
                if self.peek().kind == TokenKind::Colon {
                    self.bump();
                    self.skip_newlines();
                    let mut args = Vec::new();
                    let (a0, _) = self.expect_ident("argument after `:`")?;
                    args.push(a0);
                    while self.peek().kind == TokenKind::RightArrow {
                        self.bump();
                        self.skip_newlines();
                        let (ai, _) = self.expect_ident("argument after `->`")?;
                        args.push(ai);
                    }
                    return Ok(Expr::ActionCall {
                        name: first,
                        args,
                        span,
                    });
                }

                // 2. Action paren call: `manages(A, B)`
                if self.peek().kind == TokenKind::LParen {
                    self.bump();
                    self.skip_newlines();
                    let mut args = Vec::new();
                    while self.peek().kind != TokenKind::RParen {
                        let (ai, _) = self.expect_ident("argument in action call")?;
                        args.push(ai);
                        self.skip_newlines();
                        if self.peek().kind == TokenKind::Comma {
                            self.bump();
                            self.skip_newlines();
                        } else {
                            break;
                        }
                    }
                    self.expect(&TokenKind::RParen)?;
                    if args.is_empty() {
                        return Err(Diagnostic::new(
                            format!("action call `{first}()` requires at least 1 argument"),
                            span,
                        ));
                    }
                    return Ok(Expr::ActionCall {
                        name: first,
                        args,
                        span,
                    });
                }

                // 3. Comparison operators
                let cmp_op = match &self.peek().kind {
                    TokenKind::EqEq => {
                        self.bump();
                        Some(CmpOp::Eq)
                    }
                    TokenKind::NotEq => {
                        self.bump();
                        Some(CmpOp::NotEq)
                    }
                    TokenKind::Lt => {
                        self.bump();
                        Some(CmpOp::Lt)
                    }
                    TokenKind::Gt => {
                        self.bump();
                        Some(CmpOp::Gt)
                    }
                    TokenKind::LtEq => {
                        self.bump();
                        Some(CmpOp::LtEq)
                    }
                    TokenKind::GtEq => {
                        self.bump();
                        Some(CmpOp::GtEq)
                    }
                    TokenKind::In => {
                        self.bump();
                        Some(CmpOp::In)
                    }
                    TokenKind::Not if self.peek_n(1).kind == TokenKind::In => {
                        self.bump(); // `not`
                        self.bump(); // `in`
                        Some(CmpOp::NotIn)
                    }
                    TokenKind::Is => {
                        self.bump(); // `is`
                        if self.peek().kind == TokenKind::Not {
                            self.bump(); // `not`
                            Some(CmpOp::NotEq)
                        } else {
                            Some(CmpOp::Eq)
                        }
                    }
                    TokenKind::Assign => {
                        return Err(Diagnostic::new(
                            "unexpected `=` inside logical expression (use `==` for equality)",
                            self.peek().span,
                        ));
                    }
                    _ => None,
                };

                if let Some(op) = cmp_op {
                    self.skip_newlines();
                    let (right, _) = self.expect_ident("right-hand side of comparison")?;
                    return Ok(Expr::Compare {
                        op,
                        left: first,
                        right,
                        span,
                    });
                }

                // 4. Bare identifier (e.g. inside `employee = not employer`)
                Ok(Expr::Ident(first, span))
            }
            _ => Err(Diagnostic::new(
                format!("expected expression, found {}", tok.kind),
                tok.span,
            )),
        }
    }
}

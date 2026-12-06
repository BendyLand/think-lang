use crate::ast::*;
use crate::json::JsonValue;
use crate::lexer::Diagnostic;
use crate::parser::parse_str;
use std::collections::{HashMap, HashSet, VecDeque};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone)]
struct OrderingGroup {
    items: Vec<String>,
    ranks: HashMap<String, usize>,
}

#[derive(Debug, Clone)]
struct Constraint {
    target: String,
    expr: Expr,
    span: Span,
}

#[derive(Debug, Clone)]
struct ActionRuleDef {
    params: Vec<String>,
    body: Expr,
    #[allow(dead_code)]
    span: Span,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DefKind {
    Data,
    Variable,
    Set,
    Concept,
    Compose,
    Action,
}

#[derive(Debug, Clone)]
pub struct SymbolDef {
    pub name: String,
    pub kind: DefKind,
    pub file: Option<PathBuf>,
    pub span: Span,
}

#[derive(Debug, Clone)]
struct ActiveSolve {
    action: String,
    domain_set: HashSet<String>,
    codomain_set: HashSet<String>,
    distinct_target: bool,
    pure_mapping: bool,
    assigned: HashMap<String, String>,
    used_targets: HashSet<String>,
}

#[derive(Debug, Clone)]
pub struct Proof {
    pub summary: String,
    pub result: bool,
    pub children: Vec<Proof>,
}

impl Proof {
    pub fn render(&self) -> String {
        let mut out = String::new();
        out.push_str(&format!(
            "{} => {}\n",
            self.summary,
            if self.result { "true" } else { "false" }
        ));
        for (idx, child) in self.children.iter().enumerate() {
            let is_last = idx + 1 == self.children.len();
            child.render_into(&mut out, "  ", is_last);
        }
        out
    }

    fn render_into(&self, out: &mut String, prefix: &str, is_last: bool) {
        let branch = if is_last { "└─ " } else { "├─ " };
        out.push_str(&format!(
            "{prefix}{branch}{} => {}\n",
            self.summary,
            if self.result { "true" } else { "false" }
        ));
        let next_prefix = format!("{prefix}{}", if is_last { "   " } else { "│  " });
        for (idx, child) in self.children.iter().enumerate() {
            let child_last = idx + 1 == self.children.len();
            child.render_into(out, &next_prefix, child_last);
        }
    }

    pub fn to_json(&self) -> JsonValue {
        JsonValue::obj(vec![
            ("summary", JsonValue::Str(self.summary.clone())),
            ("result", JsonValue::Bool(self.result)),
            (
                "children",
                JsonValue::Array(self.children.iter().map(|c| c.to_json()).collect()),
            ),
        ])
    }
}

#[derive(Debug, Clone)]
pub enum ExecOutput {
    CheckBool {
        expr_str: String,
        value: bool,
    },
    CheckBindings {
        expr_str: String,
        vars: Vec<String>,
        rows: Vec<Vec<String>>,
    },
    Explain(Proof),
    AssertPass {
        expr_str: String,
    },
    FindResults {
        vars: Vec<String>,
        rows: Vec<Vec<String>>,
    },
    PossibleResults {
        target: String,
        combinations: Vec<Vec<String>>,
    },
    GivenResults {
        outputs: Vec<ExecOutput>,
    },
    SolveResults {
        action: String,
        domain: String,
        codomain: String,
        pairs: Option<Vec<(String, String)>>,
    },
}

impl ExecOutput {
    pub fn format_human(&self) -> String {
        match self {
            ExecOutput::CheckBool { expr_str, value } => {
                let icon = if *value { "✓" } else { "✗" };
                format!("{icon} ? {expr_str} => {value}")
            }
            ExecOutput::CheckBindings {
                expr_str,
                vars,
                rows,
            } => {
                if rows.is_empty() {
                    format!("✗ ? {expr_str} => false (no matching bindings)")
                } else {
                    let mut out = format!(
                        "✓ ? {expr_str} => true ({} match{}):\n",
                        rows.len(),
                        if rows.len() == 1 { "" } else { "es" }
                    );
                    for row in rows {
                        let pairs: Vec<String> = vars
                            .iter()
                            .zip(row.iter())
                            .map(|(v, val)| format!("{v} = {val}"))
                            .collect();
                        out.push_str(&format!("    {}\n", pairs.join(", ")));
                    }
                    out.trim_end().to_string()
                }
            }
            ExecOutput::Explain(proof) => format!("explain {}", proof.render().trim_end()),
            ExecOutput::AssertPass { expr_str } => {
                format!("✓ assert {expr_str}")
            }
            ExecOutput::FindResults { vars, rows } => {
                let header = vars.join(", ");
                if rows.is_empty() {
                    format!("find {header}: (none)")
                } else if vars.len() == 1 {
                    let items: Vec<&str> = rows.iter().map(|r| r[0].as_str()).collect();
                    format!("find {header} ({}): {{ {} }}", rows.len(), items.join(", "))
                } else {
                    let mut out = format!("find {header} ({}):\n", rows.len());
                    for row in rows {
                        let pairs: Vec<String> = vars
                            .iter()
                            .zip(row.iter())
                            .map(|(v, val)| format!("{v} = {val}"))
                            .collect();
                        out.push_str(&format!("  {}\n", pairs.join(", ")));
                    }
                    out.trim_end().to_string()
                }
            }
            ExecOutput::PossibleResults {
                target,
                combinations,
            } => {
                if combinations.is_empty() {
                    format!("possible {target}: (none)")
                } else {
                    let mut out = format!("possible {target} ({}):\n", combinations.len());
                    for combo in combinations {
                        out.push_str(&format!("  {}\n", combo.join(" + ")));
                    }
                    out.trim_end().to_string()
                }
            }
            ExecOutput::GivenResults { outputs } => {
                if outputs.is_empty() {
                    "given { ... }: ✓ consistent".to_string()
                } else {
                    let mut out = String::from("given {\n");
                    for item in outputs {
                        for line in item.format_human().lines() {
                            out.push_str(&format!("  {line}\n"));
                        }
                    }
                    out.push('}');
                    out
                }
            }
            ExecOutput::SolveResults {
                action,
                domain,
                codomain,
                pairs,
            } => match pairs {
                Some(list) => {
                    let mut out = format!(
                        "✓ solve {action}: {domain} -> {codomain} ({} assignment{}):\n",
                        list.len(),
                        if list.len() == 1 { "" } else { "s" }
                    );
                    for (src, dst) in list {
                        out.push_str(&format!("  {src} -> {dst}\n"));
                    }
                    out.trim_end().to_string()
                }
                None => {
                    format!("✗ solve {action}: {domain} -> {codomain} => unsatisfiable")
                }
            },
        }
    }

    pub fn to_json(&self) -> JsonValue {
        match self {
            ExecOutput::CheckBool { expr_str, value } => JsonValue::obj(vec![
                ("type", JsonValue::Str("check".into())),
                ("expr", JsonValue::Str(expr_str.clone())),
                ("value", JsonValue::Bool(*value)),
            ]),
            ExecOutput::CheckBindings {
                expr_str,
                vars,
                rows,
            } => {
                let bindings = rows
                    .iter()
                    .map(|row| {
                        JsonValue::Object(
                            vars.iter()
                                .zip(row.iter())
                                .map(|(k, v)| (k.clone(), JsonValue::Str(v.clone())))
                                .collect(),
                        )
                    })
                    .collect();
                JsonValue::obj(vec![
                    ("type", JsonValue::Str("check_bindings".into())),
                    ("expr", JsonValue::Str(expr_str.clone())),
                    ("value", JsonValue::Bool(!rows.is_empty())),
                    ("bindings", JsonValue::Array(bindings)),
                ])
            }
            ExecOutput::Explain(proof) => JsonValue::obj(vec![
                ("type", JsonValue::Str("explain".into())),
                ("proof", proof.to_json()),
            ]),
            ExecOutput::AssertPass { expr_str } => JsonValue::obj(vec![
                ("type", JsonValue::Str("assert".into())),
                ("expr", JsonValue::Str(expr_str.clone())),
                ("passed", JsonValue::Bool(true)),
            ]),
            ExecOutput::FindResults { vars, rows } => {
                let matches = rows
                    .iter()
                    .map(|row| {
                        JsonValue::Object(
                            vars.iter()
                                .zip(row.iter())
                                .map(|(k, v)| (k.clone(), JsonValue::Str(v.clone())))
                                .collect(),
                        )
                    })
                    .collect();
                JsonValue::obj(vec![
                    ("type", JsonValue::Str("find".into())),
                    (
                        "vars",
                        JsonValue::Array(vars.iter().cloned().map(JsonValue::Str).collect()),
                    ),
                    ("matches", JsonValue::Array(matches)),
                ])
            }
            ExecOutput::PossibleResults {
                target,
                combinations,
            } => JsonValue::obj(vec![
                ("type", JsonValue::Str("possible".into())),
                ("target", JsonValue::Str(target.clone())),
                (
                    "combinations",
                    JsonValue::Array(
                        combinations
                            .iter()
                            .map(|c| JsonValue::Array(c.iter().cloned().map(JsonValue::Str).collect()))
                            .collect(),
                    ),
                ),
            ]),
            ExecOutput::GivenResults { outputs } => JsonValue::obj(vec![
                ("type", JsonValue::Str("given".into())),
                (
                    "outputs",
                    JsonValue::Array(outputs.iter().map(|o| o.to_json()).collect()),
                ),
            ]),
            ExecOutput::SolveResults {
                action,
                domain,
                codomain,
                pairs,
            } => JsonValue::obj(vec![
                ("type", JsonValue::Str("solve".into())),
                ("action", JsonValue::Str(action.clone())),
                ("domain", JsonValue::Str(domain.clone())),
                ("codomain", JsonValue::Str(codomain.clone())),
                ("satisfiable", JsonValue::Bool(pairs.is_some())),
                (
                    "assignments",
                    match pairs {
                        Some(list) => JsonValue::Object(
                            list.iter()
                                .map(|(k, v)| (k.clone(), JsonValue::Str(v.clone())))
                                .collect(),
                        ),
                        None => JsonValue::Null,
                    },
                ),
            ]),
        }
    }
}

#[derive(Default, Clone)]
pub struct Engine {
    /// All known symbolic atoms/variables in declaration order
    entities: Vec<String>,
    entity_set: HashSet<String>,
    /// Explicitly declared raw data symbols (`employer`, `employee`)
    raw_data: HashSet<String>,
    /// Active variables/instances (things given data via `<-`, ordered/grouped, or in action facts)
    variables: Vec<String>,
    variable_set: HashSet<String>,
    /// Direct `<-` edges: `child_var -> [parent_label, ...]`
    direct_parents: HashMap<String, Vec<String>>,
    /// Composite definitions: `timmy -> [alice, bob]`
    components: HashMap<String, Vec<String>>,
    /// Named sets: `staff = { alice, bob }`
    named_sets: HashMap<String, Vec<String>>,
    /// Set algebra definitions (`reviewers = leadership | legal`) re-evaluated during materialization
    set_defs: Vec<(String, SetExpr)>,
    /// Implicit ordering blocks `[ a, b, c ]`
    orderings: Vec<OrderingGroup>,
    /// Composition rules: `child = parent + distinct parent`
    compose_rules: HashMap<String, (Vec<ComposePart>, Span)>,
    /// Constraints on existing data/variables: `employee = not employer`
    constraints: Vec<Constraint>,
    /// Derived unary concepts: `leadership = manager or upper-manager`
    derived_concepts: HashMap<String, (Expr, Span)>,
    /// Ground action facts: `(name, arity) -> Set of tuples` (preserving order in Vec)
    action_facts: HashMap<(String, usize), Vec<Vec<String>>>,
    /// Parameterized action rules: `(name, arity) -> [ActionRuleDef]`
    action_rules: HashMap<(String, usize), Vec<ActionRuleDef>>,
    /// Relational traits (`symmetric`, `transitive`) declared on binary actions
    action_traits: HashMap<String, HashSet<RelTrait>>,

    // ---- File Import & Editor Metadata ----
    current_file: Option<PathBuf>,
    base_dir: Option<PathBuf>,
    loaded_files: HashSet<PathBuf>,
    import_stack: Vec<PathBuf>,
    symbol_defs: HashMap<String, SymbolDef>,
    doc_symbols: Vec<SymbolDef>,

    // ---- Materialized / Derived Caches ----
    dirty: bool,
    /// Transitive closure of labels/concepts carried by each entity
    lineage: HashMap<String, HashSet<String>>,
    /// Materialized truth table for action predicates `(name, args) -> true`
    action_cache: HashMap<(String, usize), HashSet<Vec<String>>>,
    /// Transient backtracking assignment state during `solve`
    active_solve: Option<ActiveSolve>,
}

impl Engine {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn set_current_file(&mut self, path: impl AsRef<Path>) {
        let p = path.as_ref().to_path_buf();
        if let Some(parent) = p.parent() {
            if !parent.as_os_str().is_empty() {
                self.base_dir = Some(parent.to_path_buf());
            }
        }
        if let Ok(canon) = fs::canonicalize(&p) {
            self.loaded_files.insert(canon.clone());
            self.import_stack = vec![canon.clone()];
            self.current_file = Some(canon);
        } else {
            self.import_stack.clear();
            self.current_file = Some(p);
        }
    }

    pub fn set_base_dir(&mut self, dir: impl AsRef<Path>) {
        self.base_dir = Some(dir.as_ref().to_path_buf());
    }

    pub fn symbol_defs(&self) -> &HashMap<String, SymbolDef> {
        &self.symbol_defs
    }

    pub fn doc_symbols(&self) -> &[SymbolDef] {
        &self.doc_symbols
    }

    fn record_def(&mut self, name: &str, span: Span, kind: DefKind, overwrite_kind: bool) {
        let def = SymbolDef {
            name: name.to_string(),
            kind,
            file: self.current_file.clone(),
            span,
        };
        if self.import_stack.len() <= 1 {
            self.doc_symbols.push(def.clone());
        }
        if overwrite_kind || !self.symbol_defs.contains_key(name) {
            self.symbol_defs.insert(name.to_string(), def);
        }
    }

    pub fn execute_program(&mut self, stmts: &[Stmt]) -> Result<Vec<ExecOutput>, Diagnostic> {
        let mut outputs = Vec::new();
        for stmt in stmts {
            let mut stmt_outs = self.execute_stmt_multi(stmt)?;
            outputs.append(&mut stmt_outs);
        }
        // Always ensure constraints hold even if there were no trailing queries
        self.ensure_materialized()?;
        Ok(outputs)
    }

    pub fn execute_stmt(&mut self, stmt: &Stmt) -> Result<Option<ExecOutput>, Diagnostic> {
        let mut outs = self.execute_stmt_multi(stmt)?;
        Ok(outs.pop())
    }

    fn execute_stmt_multi(&mut self, stmt: &Stmt) -> Result<Vec<ExecOutput>, Diagnostic> {
        match stmt {
            Stmt::Use { path, span } => self.execute_use(path, *span),
            Stmt::DataDecl { name, span } => {
                self.register_entity(name);
                self.raw_data.insert(name.clone());
                self.record_def(name, *span, DefKind::Data, false);
                self.dirty = true;
                Ok(Vec::new())
            }
            Stmt::Fact { name, rhs, span } => {
                self.apply_fact(name, rhs);
                self.record_def(name, *span, DefKind::Variable, false);
                self.dirty = true;
                Ok(Vec::new())
            }
            Stmt::Without { target, span } => {
                self.apply_retraction(target, *span)?;
                self.dirty = true;
                Ok(Vec::new())
            }
            Stmt::OrderedGroup {
                items,
                shared_rhs,
                span,
            } => {
                let mut ranks = HashMap::new();
                let mut group_names = Vec::new();
                for (idx, item) in items.iter().enumerate() {
                    if ranks.contains_key(&item.name) {
                        return Err(Diagnostic::new(
                            format!("duplicate item `{}` in ordered `[ ... ]` group", item.name),
                            item.span,
                        ));
                    }
                    self.register_variable(&item.name);
                    self.record_def(&item.name, item.span, DefKind::Variable, false);
                    if let Some(rhs) = &item.rhs {
                        self.apply_fact(&item.name, rhs);
                    }
                    if let Some(shared) = shared_rhs {
                        self.apply_fact(&item.name, shared);
                    }
                    ranks.insert(item.name.clone(), idx);
                    group_names.push(item.name.clone());
                }
                let _ = span;
                self.orderings.push(OrderingGroup {
                    items: group_names,
                    ranks,
                });
                self.dirty = true;
                Ok(Vec::new())
            }
            Stmt::SetGroup {
                items, shared_rhs, ..
            } => {
                for item in items {
                    self.register_variable(&item.name);
                    self.record_def(&item.name, item.span, DefKind::Variable, false);
                    if let Some(rhs) = &item.rhs {
                        self.apply_fact(&item.name, rhs);
                    }
                    if let Some(shared) = shared_rhs {
                        self.apply_fact(&item.name, shared);
                    }
                }
                self.dirty = true;
                Ok(Vec::new())
            }
            Stmt::NamedSet { name, expr, span } => {
                self.register_and_validate_set_expr(expr)?;
                self.record_def(name, *span, DefKind::Set, true);
                let initial = self.eval_set_expr(expr);
                self.named_sets.insert(name.clone(), initial);
                if let Some(existing) = self.set_defs.iter_mut().find(|(n, _)| n == name) {
                    existing.1 = expr.clone();
                } else {
                    self.set_defs.push((name.clone(), expr.clone()));
                }
                self.dirty = true;
                Ok(Vec::new())
            }
            Stmt::ComposeRule { name, parts, span } => {
                for p in parts {
                    if !self.is_known_symbol(&p.label) {
                        return Err(self.unknown_symbol_error(&p.label, *span));
                    }
                }
                self.register_entity(name);
                self.record_def(name, *span, DefKind::Compose, true);
                self.compose_rules
                    .insert(name.clone(), (parts.clone(), *span));
                self.dirty = true;
                Ok(Vec::new())
            }
            Stmt::ConceptRule { name, expr, span } => {
                self.validate_expr_symbols(expr, &HashSet::new(), true)?;
                if self.entity_set.contains(name) || self.named_sets.contains_key(name) {
                    // Existing data/variable -> attach as a logical invariant/constraint!
                    self.constraints.push(Constraint {
                        target: name.clone(),
                        expr: expr.clone(),
                        span: *span,
                    });
                } else {
                    // Brand-new symbol -> define as a derived concept!
                    self.record_def(name, *span, DefKind::Concept, true);
                    self.derived_concepts
                        .insert(name.clone(), (expr.clone(), *span));
                }
                self.dirty = true;
                Ok(Vec::new())
            }
            Stmt::QueryAssign { name, query, span } => {
                if query.vars.len() != 1 {
                    return Err(Diagnostic::new(
                        format!(
                            "cannot assign multi-variable `find` query to set `{name}` (expected 1 query variable, found {})",
                            query.vars.len()
                        ),
                        *span,
                    ));
                }
                self.ensure_materialized()?;
                let rows = self.solve_find(query)?;
                let members: Vec<String> = rows.into_iter().map(|mut r| r.remove(0)).collect();
                self.set_defs.retain(|(n, _)| n != name);
                self.named_sets.insert(name.clone(), members);
                self.record_def(name, *span, DefKind::Set, true);
                self.dirty = true;
                Ok(Vec::new())
            }
            Stmt::ActionFact {
                name,
                arg_sets,
                span,
            } => {
                let arity = arg_sets.len();
                if self.action_traits.contains_key(name) && arity != 2 {
                    return Err(Diagnostic::new(
                        format!(
                            "action `{name}` has relational traits (`symmetric`/`transitive`) and must take 2 arguments, found {arity}"
                        ),
                        *span,
                    ));
                }
                self.record_def(name, *span, DefKind::Action, false);
                let tuples = cartesian_product(arg_sets);
                for tup in &tuples {
                    for item in tup {
                        self.register_variable(item);
                    }
                }
                let entry = self
                    .action_facts
                    .entry((name.clone(), arity))
                    .or_default();
                for tup in tuples {
                    if !entry.contains(&tup) {
                        entry.push(tup);
                    }
                }
                self.dirty = true;
                Ok(Vec::new())
            }
            Stmt::ActionRule {
                name,
                params,
                body,
                span,
            } => {
                if self.action_traits.contains_key(name) && params.len() != 2 {
                    return Err(Diagnostic::new(
                        format!(
                            "action `{name}` has relational traits (`symmetric`/`transitive`) and must take 2 arguments, found {}",
                            params.len()
                        ),
                        *span,
                    ));
                }
                let mut bound = HashSet::new();
                for p in params {
                    if !bound.insert(p.clone()) {
                        return Err(Diagnostic::new(
                            format!("duplicate parameter `{p}` in action rule `{name}`"),
                            *span,
                        ));
                    }
                }
                self.record_def(name, *span, DefKind::Action, true);
                // Temporarily register `(name, params.len())` so self-recursive rules pass validation!
                let key = (name.clone(), params.len());
                self.action_rules.entry(key.clone()).or_default();
                if let Err(e) = self.validate_expr_symbols(body, &bound, false) {
                    if self.action_rules.get(&key).map_or(false, |v| v.is_empty()) {
                        self.action_rules.remove(&key);
                    }
                    return Err(e);
                }
                self.action_rules.entry(key).or_default().push(ActionRuleDef {
                    params: params.clone(),
                    body: body.clone(),
                    span: *span,
                });
                self.dirty = true;
                Ok(Vec::new())
            }
            Stmt::TraitDecl {
                kind,
                targets,
                span,
            } => {
                for t in targets {
                    let bad_arity = self
                        .action_facts
                        .keys()
                        .chain(self.action_rules.keys())
                        .find(|(n, a)| n == t && *a != 2)
                        .map(|(_, a)| *a);
                    if let Some(a) = bad_arity {
                        return Err(Diagnostic::new(
                            format!(
                                "`{kind}` trait requires a binary (2-argument) action, but `{t}` has arity {a}"
                            ),
                            *span,
                        ));
                    }
                    self.action_traits.entry(t.clone()).or_default().insert(*kind);
                    self.action_facts.entry((t.clone(), 2)).or_default();
                    self.record_def(t, *span, DefKind::Action, false);
                }
                self.dirty = true;
                Ok(Vec::new())
            }
            Stmt::Given { body, .. } => {
                let mut fork = self.clone();
                let sub_outputs = fork.execute_program(body)?;
                Ok(vec![ExecOutput::GivenResults {
                    outputs: sub_outputs,
                }])
            }
            Stmt::Solve(query) => {
                let out = self.solve_relation(query)?;
                Ok(vec![out])
            }
            Stmt::Check { expr, .. } => {
                self.ensure_materialized()?;
                let free_vars = self.collect_free_query_vars(expr)?;
                if free_vars.is_empty() {
                    let val = self.eval_closed(expr, &HashMap::new(), None)?;
                    Ok(vec![ExecOutput::CheckBool {
                        expr_str: expr.to_string(),
                        value: val,
                    }])
                } else {
                    let q = FindQuery {
                        vars: free_vars
                            .iter()
                            .map(|v| VarSpec {
                                name: v.clone(),
                                domain: None,
                            })
                            .collect(),
                        condition: Some(expr.clone()),
                        span: expr.span(),
                    };
                    let rows = self.solve_find(&q)?;
                    Ok(vec![ExecOutput::CheckBindings {
                        expr_str: expr.to_string(),
                        vars: free_vars,
                        rows,
                    }])
                }
            }
            Stmt::Explain { expr, .. } => {
                self.ensure_materialized()?;
                self.validate_expr_symbols(expr, &HashSet::new(), false)?;
                let free = self.collect_free_query_vars(expr)?;
                if !free.is_empty() {
                    return Err(Diagnostic::new(
                        format!(
                            "`explain` requires concrete entities, found unbound variable `{}`",
                            free[0]
                        ),
                        expr.span(),
                    )
                    .with_hint(
                        "use `find` to search for unknown variables, then `explain` a specific result",
                    ));
                }
                let mut visited = HashSet::new();
                let proof = self.explain_expr_rec(expr, &HashMap::new(), None, &mut visited)?;
                Ok(vec![ExecOutput::Explain(proof)])
            }
            Stmt::Assert { expr, span } => {
                self.ensure_materialized()?;
                let free = self.collect_free_query_vars(expr)?;
                if !free.is_empty() {
                    return Err(Diagnostic::new(
                        format!(
                            "`assert` requires a closed logical expression, found unbound variable `{}`",
                            free[0]
                        ),
                        *span,
                    ));
                }
                let val = self.eval_closed(expr, &HashMap::new(), None)?;
                if !val {
                    let mut visited = HashSet::new();
                    let proof =
                        self.explain_expr_rec(expr, &HashMap::new(), None, &mut visited)?;
                    return Err(Diagnostic::new(
                        format!("assertion failed: `{expr}` evaluated to false"),
                        *span,
                    )
                    .with_hint(proof.render().trim().replace('\n', "\n           ")));
                }
                Ok(vec![ExecOutput::AssertPass {
                    expr_str: expr.to_string(),
                }])
            }
            Stmt::Find(query) => {
                self.ensure_materialized()?;
                let rows = self.solve_find(query)?;
                let vars = query.vars.iter().map(|v| v.name.clone()).collect();
                Ok(vec![ExecOutput::FindResults { vars, rows }])
            }
            Stmt::Possible { target, span } => {
                self.ensure_materialized()?;
                let Some((parts, _)) = self.compose_rules.get(target).cloned() else {
                    return Err(Diagnostic::new(
                        format!(
                            "`{target}` does not have a `+` composition rule (e.g. `{target} = a + b`)"
                        ),
                        *span,
                    ));
                };
                let combinations = self.generate_possible_combinations(&parts);
                Ok(vec![ExecOutput::PossibleResults {
                    target: target.clone(),
                    combinations,
                }])
            }
        }
    }

    // ---- File Import (`use`) ----

    fn execute_use(&mut self, raw_path: &str, span: Span) -> Result<Vec<ExecOutput>, Diagnostic> {
        let base = self
            .current_file
            .as_ref()
            .and_then(|p| p.parent().map(|d| d.to_path_buf()))
            .or_else(|| self.base_dir.clone())
            .unwrap_or_else(|| PathBuf::from("."));

        let candidate = if Path::new(raw_path).is_absolute() {
            PathBuf::from(raw_path)
        } else {
            base.join(raw_path)
        };

        let canon = fs::canonicalize(&candidate).map_err(|err| {
            Diagnostic::new(
                format!("could not read imported file `{raw_path}`: {err}"),
                span,
            )
        })?;

        if self.import_stack.contains(&canon) {
            return Err(Diagnostic::new(
                format!("circular `use` import detected for `{raw_path}`"),
                span,
            ));
        }

        if self.loaded_files.contains(&canon) {
            return Ok(Vec::new());
        }

        let display_name = candidate.to_string_lossy().to_string();
        let src = fs::read_to_string(&canon).map_err(|err| {
            Diagnostic::new(
                format!("could not read imported file `{raw_path}`: {err}"),
                span,
            )
        })?;

        let stmts = parse_str(&src)
            .map_err(|d| d.with_source_if_unset(display_name.clone(), src.clone()))?;

        let prev_file = self.current_file.replace(canon.clone());
        self.loaded_files.insert(canon.clone());
        self.import_stack.push(canon);

        let res = self.execute_program(&stmts);

        self.import_stack.pop();
        self.current_file = prev_file;

        let _outs = res.map_err(|d| d.with_source_if_unset(display_name, src))?;
        // Imported files contribute declarations, facts, rules, sets, solved relations,
        // and verified assertions without echoing their standalone query outputs.
        Ok(Vec::new())
    }

    // ---- Registration, Retraction & Set Algebra Helpers ----

    fn register_entity(&mut self, name: &str) {
        if self.entity_set.insert(name.to_string()) {
            self.entities.push(name.to_string());
        }
    }

    fn register_variable(&mut self, name: &str) {
        self.register_entity(name);
        if self.variable_set.insert(name.to_string()) {
            self.variables.push(name.to_string());
        }
    }

    fn apply_fact(&mut self, name: &str, rhs: &FactRhs) {
        self.register_variable(name);
        match rhs {
            FactRhs::Single(parent) => {
                self.register_entity(parent);
                let list = self.direct_parents.entry(name.to_string()).or_default();
                if !list.contains(parent) {
                    list.push(parent.clone());
                }
            }
            FactRhs::Labels(labels) => {
                for label in labels {
                    self.register_entity(label);
                    let list = self.direct_parents.entry(name.to_string()).or_default();
                    if !list.contains(label) {
                        list.push(label.clone());
                    }
                }
            }
            FactRhs::Composite(parts) => {
                for p in parts {
                    self.register_variable(p);
                }
                self.components.insert(name.to_string(), parts.clone());
            }
        }
    }

    fn apply_retraction(&mut self, target: &RetractTarget, span: Span) -> Result<(), Diagnostic> {
        match target {
            RetractTarget::Fact { name, rhs } => {
                if !self.is_known_symbol(name) {
                    return Err(self.unknown_symbol_error(name, span));
                }
                match rhs {
                    FactRhs::Single(parent) => {
                        if !self.is_known_symbol(parent) {
                            return Err(self.unknown_symbol_error(parent, span));
                        }
                        if let Some(list) = self.direct_parents.get_mut(name) {
                            list.retain(|p| p != parent);
                        }
                    }
                    FactRhs::Labels(labels) => {
                        for label in labels {
                            if !self.is_known_symbol(label) {
                                return Err(self.unknown_symbol_error(label, span));
                            }
                        }
                        if let Some(list) = self.direct_parents.get_mut(name) {
                            list.retain(|p| !labels.contains(p));
                        }
                    }
                    FactRhs::Composite(parts) => {
                        for p in parts {
                            if !self.is_known_symbol(p) {
                                return Err(self.unknown_symbol_error(p, span));
                            }
                        }
                        if self.components.get(name) == Some(parts) {
                            self.components.remove(name);
                        }
                    }
                }
                Ok(())
            }
            RetractTarget::ActionFact { name, arg_sets } => {
                let arity = arg_sets.len();
                let key = (name.clone(), arity);
                if !self.action_facts.contains_key(&key) && !self.action_rules.contains_key(&key) {
                    return Err(Diagnostic::new(format!("unknown action `{name}`"), span));
                }
                let tuples = cartesian_product(arg_sets);
                for tup in &tuples {
                    for item in tup {
                        if !self.is_known_symbol(item) {
                            return Err(self.unknown_symbol_error(item, span));
                        }
                    }
                }
                if let Some(entry) = self.action_facts.get_mut(&key) {
                    entry.retain(|t| !tuples.contains(t));
                }
                Ok(())
            }
        }
    }

    fn register_and_validate_set_expr(&mut self, expr: &SetExpr) -> Result<(), Diagnostic> {
        match expr {
            SetExpr::Literal(members, _) => {
                for m in members {
                    self.register_variable(m);
                }
                Ok(())
            }
            SetExpr::Ref(sym, span) => {
                if !self.is_known_symbol(sym) {
                    Err(self.unknown_symbol_error(sym, *span))
                } else {
                    Ok(())
                }
            }
            SetExpr::Binary { left, right, .. } => {
                self.register_and_validate_set_expr(left)?;
                self.register_and_validate_set_expr(right)
            }
        }
    }

    fn eval_set_expr(&self, expr: &SetExpr) -> Vec<String> {
        match expr {
            SetExpr::Literal(members, _) => {
                let mut seen = HashSet::new();
                let mut out = Vec::with_capacity(members.len());
                for m in members {
                    if seen.insert(m.clone()) {
                        out.push(m.clone());
                    }
                }
                out
            }
            SetExpr::Ref(sym, _) => self.domain_for(Some(sym)),
            SetExpr::Binary {
                op, left, right, ..
            } => {
                let l = self.eval_set_expr(left);
                let r = self.eval_set_expr(right);
                match op {
                    SetOp::Union => {
                        let mut seen: HashSet<String> = l.iter().cloned().collect();
                        let mut out = l;
                        for item in r {
                            if seen.insert(item.clone()) {
                                out.push(item);
                            }
                        }
                        out
                    }
                    SetOp::Intersect => {
                        let r_set: HashSet<&str> = r.iter().map(|s| s.as_str()).collect();
                        l.into_iter().filter(|x| r_set.contains(x.as_str())).collect()
                    }
                    SetOp::Diff => {
                        let r_set: HashSet<&str> = r.iter().map(|s| s.as_str()).collect();
                        l.into_iter()
                            .filter(|x| !r_set.contains(x.as_str()))
                            .collect()
                    }
                }
            }
        }
    }

    fn is_known_symbol(&self, sym: &str) -> bool {
        self.entity_set.contains(sym)
            || self.named_sets.contains_key(sym)
            || self.derived_concepts.contains_key(sym)
            || self.compose_rules.contains_key(sym)
    }

    fn is_logic_var_candidate(&self, sym: &str) -> bool {
        !self.is_known_symbol(sym)
            && (sym == "_" || sym.chars().next().map_or(false, |c| c.is_ascii_uppercase()))
    }

    fn unknown_symbol_error(&self, sym: &str, span: Span) -> Diagnostic {
        let mut candidates: Vec<&str> = self
            .entities
            .iter()
            .map(|s| s.as_str())
            .chain(self.named_sets.keys().map(|s| s.as_str()))
            .chain(self.derived_concepts.keys().map(|s| s.as_str()))
            .collect();
        candidates.sort_unstable();
        candidates.dedup();

        let best = candidates
            .into_iter()
            .map(|c| (edit_distance(sym, c), c))
            .filter(|(d, _)| *d <= 3)
            .min_by_key(|(d, _)| *d);

        let diag = Diagnostic::new(format!("unknown data or variable `{sym}`"), span);
        if let Some((_, suggestion)) = best {
            diag.with_hint(format!("did you mean `{suggestion}`?"))
        } else {
            diag.with_hint(
                "declare raw data first, or start unbound logic variables with an uppercase letter",
            )
        }
    }

    fn validate_term(&self, term: &str, bound: &HashSet<String>, span: Span) -> Result<(), Diagnostic> {
        if bound.contains(term) || self.is_known_symbol(term) || self.is_logic_var_candidate(term) {
            Ok(())
        } else {
            Err(self.unknown_symbol_error(term, span))
        }
    }

    fn validate_expr_symbols(
        &self,
        expr: &Expr,
        bound: &HashSet<String>,
        allow_implicit_subject: bool,
    ) -> Result<(), Diagnostic> {
        match expr {
            Expr::Ident(name, span) => {
                if !allow_implicit_subject {
                    return Err(Diagnostic::new(
                        format!(
                            "bare identifier `{name}` cannot be used as a standalone condition here"
                        ),
                        *span,
                    )
                    .with_hint(format!(
                        "compare it against a variable (e.g. `A == {name}`) or invoke an action"
                    )));
                }
                if !self.is_known_symbol(name) {
                    return Err(self.unknown_symbol_error(name, *span));
                }
                Ok(())
            }
            Expr::SubjectOrder { right, span, .. } => {
                if !allow_implicit_subject {
                    return Err(Diagnostic::new(
                        "implicit ordering expression requires a concept definition (`name = > target`)",
                        *span,
                    ));
                }
                if !self.is_known_symbol(right) {
                    return Err(self.unknown_symbol_error(right, *span));
                }
                Ok(())
            }
            Expr::Not(inner, _) => self.validate_expr_symbols(inner, bound, allow_implicit_subject),
            Expr::Binary { left, right, .. } => {
                self.validate_expr_symbols(left, bound, allow_implicit_subject)?;
                self.validate_expr_symbols(right, bound, allow_implicit_subject)
            }
            Expr::Compare {
                left, right, span, ..
            } => {
                self.validate_term(left, bound, *span)?;
                self.validate_term(right, bound, *span)
            }
            Expr::Distinct { args, span } => {
                for a in args {
                    self.validate_term(a, bound, *span)?;
                }
                Ok(())
            }
            Expr::ActionCall { name, args, span } => {
                let key = (name.clone(), args.len());
                let exists = self.action_facts.contains_key(&key)
                    || self.action_rules.contains_key(&key)
                    || self
                        .active_solve
                        .as_ref()
                        .map_or(false, |s| s.action == *name && args.len() == 2);
                if !exists {
                    let other_arity = self
                        .action_facts
                        .keys()
                        .chain(self.action_rules.keys())
                        .find(|(n, _)| n == name)
                        .map(|(_, a)| *a);
                    if let Some(expected_arity) = other_arity {
                        return Err(Diagnostic::new(
                            format!(
                                "action `{name}` expects {expected_arity} argument(s), found {}",
                                args.len()
                            ),
                            *span,
                        ));
                    }
                    return Err(Diagnostic::new(format!("unknown action `{name}`"), *span));
                }
                for a in args {
                    self.validate_term(a, bound, *span)?;
                }
                Ok(())
            }
            Expr::Quantifier {
                var,
                domain,
                body,
                span,
                ..
            } => {
                if let Some(d) = domain {
                    if !self.is_known_symbol(d) {
                        return Err(self.unknown_symbol_error(d, *span));
                    }
                }
                let mut next_bound = bound.clone();
                next_bound.insert(var.clone());
                self.validate_expr_symbols(body, &next_bound, allow_implicit_subject)
            }
            Expr::Contradicts { .. } => {
                // Statements inside `contradicts { ... }` are validated when executed on the forked KB
                Ok(())
            }
        }
    }

    fn collect_free_query_vars(&self, expr: &Expr) -> Result<Vec<String>, Diagnostic> {
        let mut bound = HashSet::new();
        self.validate_expr_symbols(expr, &bound, false)?;
        let mut free = Vec::new();
        let mut seen = HashSet::new();
        self.collect_vars_rec(expr, &mut bound, &mut free, &mut seen);
        Ok(free)
    }

    fn collect_vars_rec(
        &self,
        expr: &Expr,
        bound: &mut HashSet<String>,
        free: &mut Vec<String>,
        seen: &mut HashSet<String>,
    ) {
        let mut maybe_push = |sym: &str, bound: &HashSet<String>| {
            if !bound.contains(sym) && self.is_logic_var_candidate(sym) && sym != "_" {
                if seen.insert(sym.to_string()) {
                    free.push(sym.to_string());
                }
            }
        };

        match expr {
            Expr::Ident(_, _) | Expr::SubjectOrder { .. } => {}
            Expr::Not(inner, _) => self.collect_vars_rec(inner, bound, free, seen),
            Expr::Binary { left, right, .. } => {
                self.collect_vars_rec(left, bound, free, seen);
                self.collect_vars_rec(right, bound, free, seen);
            }
            Expr::Compare { left, right, .. } => {
                maybe_push(left, bound);
                maybe_push(right, bound);
            }
            Expr::Distinct { args, .. } | Expr::ActionCall { args, .. } => {
                for a in args {
                    maybe_push(a, bound);
                }
            }
            Expr::Quantifier { var, body, .. } => {
                let inserted = bound.insert(var.clone());
                self.collect_vars_rec(body, bound, free, seen);
                if inserted {
                    bound.remove(var);
                }
            }
            Expr::Contradicts { stmts, .. } => {
                for s in stmts {
                    self.collect_stmt_slot_vars(s, bound, free, seen);
                }
            }
        }
    }

    fn collect_stmt_slot_vars(
        &self,
        stmt: &Stmt,
        bound: &HashSet<String>,
        free: &mut Vec<String>,
        seen: &mut HashSet<String>,
    ) {
        let mut maybe_push = |sym: &str| {
            if !bound.contains(sym) && self.is_logic_var_candidate(sym) && sym != "_" {
                if seen.insert(sym.to_string()) {
                    free.push(sym.to_string());
                }
            }
        };
        match stmt {
            Stmt::Fact { name, rhs, .. } => {
                maybe_push(name);
                match rhs {
                    FactRhs::Single(p) => maybe_push(p),
                    FactRhs::Composite(ps) | FactRhs::Labels(ps) => {
                        for p in ps {
                            maybe_push(p);
                        }
                    }
                }
            }
            Stmt::ActionFact { arg_sets, .. } => {
                for slot in arg_sets {
                    for item in slot {
                        maybe_push(item);
                    }
                }
            }
            Stmt::Without { target, .. } => match target {
                RetractTarget::Fact { name, rhs } => {
                    maybe_push(name);
                    match rhs {
                        FactRhs::Single(p) => maybe_push(p),
                        FactRhs::Composite(ps) | FactRhs::Labels(ps) => {
                            for p in ps {
                                maybe_push(p);
                            }
                        }
                    }
                }
                RetractTarget::ActionFact { arg_sets, .. } => {
                    for slot in arg_sets {
                        for item in slot {
                            maybe_push(item);
                        }
                    }
                }
            },
            _ => {}
        }
    }

    fn substitute_stmt(&self, stmt: &Stmt, env: &HashMap<String, String>) -> Stmt {
        if env.is_empty() {
            return stmt.clone();
        }
        let sub = |s: &str| self.resolve(s, env).to_string();
        let sub_rhs = |rhs: &FactRhs| match rhs {
            FactRhs::Single(p) => FactRhs::Single(sub(p)),
            FactRhs::Composite(ps) => FactRhs::Composite(ps.iter().map(|p| sub(p)).collect()),
            FactRhs::Labels(ps) => FactRhs::Labels(ps.iter().map(|p| sub(p)).collect()),
        };
        match stmt {
            Stmt::Fact { name, rhs, span } => Stmt::Fact {
                name: sub(name),
                rhs: sub_rhs(rhs),
                span: *span,
            },
            Stmt::ActionFact {
                name,
                arg_sets,
                span,
            } => Stmt::ActionFact {
                name: name.clone(),
                arg_sets: arg_sets
                    .iter()
                    .map(|slot| slot.iter().map(|x| sub(x)).collect())
                    .collect(),
                span: *span,
            },
            Stmt::Without { target, span } => {
                let next_target = match target {
                    RetractTarget::Fact { name, rhs } => RetractTarget::Fact {
                        name: sub(name),
                        rhs: sub_rhs(rhs),
                    },
                    RetractTarget::ActionFact { name, arg_sets } => RetractTarget::ActionFact {
                        name: name.clone(),
                        arg_sets: arg_sets
                            .iter()
                            .map(|slot| slot.iter().map(|x| sub(x)).collect())
                            .collect(),
                    },
                };
                Stmt::Without {
                    target: next_target,
                    span: *span,
                }
            }
            other => other.clone(),
        }
    }

    // ---- Fixpoint Materialization & Constraint Checking ----

    pub fn ensure_materialized(&mut self) -> Result<(), Diagnostic> {
        if !self.dirty {
            return Ok(());
        }

        // 1. Initialize lineage: every entity starts with itself
        self.lineage.clear();
        for e in &self.entities {
            let mut set = HashSet::new();
            set.insert(e.clone());
            self.lineage.insert(e.clone(), set);
        }

        // 2. Initialize action_cache with ground action_facts
        self.action_cache.clear();
        for (key, tuples) in &self.action_facts {
            let set: HashSet<Vec<String>> = tuples.iter().cloned().collect();
            self.action_cache.insert(key.clone(), set);
        }
        for key in self.action_rules.keys() {
            self.action_cache.entry(key.clone()).or_default();
        }
        for t_name in self.action_traits.keys() {
            self.action_cache.entry((t_name.clone(), 2)).or_default();
        }

        // 3. Joint Fixpoint Loop over Lineage, ComposeRules, DerivedConcepts, SetDefs, ActionRules, and Traits
        let universe = self.domain_entities();
        let all_ents = self.entities.clone();
        let compose_keys: Vec<(String, Vec<ComposePart>)> = self
            .compose_rules
            .iter()
            .map(|(k, (p, _))| (k.clone(), p.clone()))
            .collect();
        let concept_keys: Vec<(String, Expr)> = self
            .derived_concepts
            .iter()
            .map(|(k, (e, _))| (k.clone(), e.clone()))
            .collect();
        let set_defs = self.set_defs.clone();
        let action_keys: Vec<((String, usize), Vec<ActionRuleDef>)> = self
            .action_rules
            .iter()
            .map(|(k, r)| (k.clone(), r.clone()))
            .collect();
        let trait_keys: Vec<(String, HashSet<RelTrait>)> = self
            .action_traits
            .iter()
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect();

        let max_iters = 128;
        for _iter in 0..max_iters {
            let mut changed = false;

            // 3a. Direct `<-` and derived concept transitive closure
            for e in &all_ents {
                let current_labels: Vec<String> = self
                    .lineage
                    .get(e)
                    .map(|s| s.iter().cloned().collect())
                    .unwrap_or_default();
                let mut additions = Vec::new();
                for lbl in &current_labels {
                    if let Some(parents) = self.direct_parents.get(lbl) {
                        for p in parents {
                            additions.push(p.clone());
                        }
                    }
                    if let Some(lbl_lin) = self.lineage.get(lbl) {
                        additions.extend(lbl_lin.iter().cloned());
                    }
                }
                let entry = self.lineage.entry(e.clone()).or_default();
                for a in additions {
                    if entry.insert(a) {
                        changed = true;
                    }
                }
            }

            // 3b. Composition rules (`child = parent + distinct parent`)
            for (rule_name, parts) in &compose_keys {
                for e in &all_ents {
                    if let Some(comps) = self.components.get(e) {
                        if self.matches_composition(comps, parts) {
                            if self
                                .lineage
                                .entry(e.clone())
                                .or_default()
                                .insert(rule_name.clone())
                            {
                                changed = true;
                            }
                        }
                    }
                }
            }

            // 3c. Derived unary concepts (`leadership = manager or upper-manager`)
            for (concept_name, expr) in &concept_keys {
                for e in &all_ents {
                    let holds = self.eval_closed(expr, &HashMap::new(), Some(e))?;
                    let entry = self.lineage.entry(e.clone()).or_default();
                    if holds {
                        if entry.insert(concept_name.clone()) {
                            changed = true;
                        }
                    } else if entry.remove(concept_name) {
                        changed = true;
                    }
                }
            }

            // 3d. Set algebra expressions (`reviewers = leadership | legal`)
            for (set_name, set_expr) in &set_defs {
                let next_members = self.eval_set_expr(set_expr);
                if self.named_sets.get(set_name) != Some(&next_members) {
                    self.named_sets.insert(set_name.clone(), next_members);
                    changed = true;
                }
            }

            // 3e. Action rules & relational traits (`symmetric`, `transitive`) stratified fixpoint
            if !universe.is_empty() && (!action_keys.is_empty() || !trait_keys.is_empty()) {
                let mut next_actions: HashMap<(String, usize), HashSet<Vec<String>>> =
                    HashMap::new();
                for (key, tuples) in &self.action_facts {
                    next_actions.insert(key.clone(), tuples.iter().cloned().collect());
                }
                for ((act_name, arity), rules) in &action_keys {
                    let key = (act_name.clone(), *arity);
                    let mut updated_set = next_actions.entry(key.clone()).or_default().clone();
                    if universe.len().saturating_pow(*arity as u32) <= 25_000 {
                        for tup in power_tuples(&universe, *arity) {
                            if updated_set.contains(&tup) {
                                continue;
                            }
                            for rule in rules {
                                let mut env = HashMap::with_capacity(*arity);
                                for (p, val) in rule.params.iter().zip(tup.iter()) {
                                    env.insert(p.clone(), val.clone());
                                }
                                if self.eval_closed(&rule.body, &env, None)? {
                                    updated_set.insert(tup);
                                    break;
                                }
                            }
                        }
                    }
                    next_actions.insert(key, updated_set);
                }

                // Apply `symmetric` and `transitive` closures on binary relations
                for (t_name, traits) in &trait_keys {
                    let key = (t_name.clone(), 2);
                    let set = next_actions.entry(key).or_default();
                    let is_sym = traits.contains(&RelTrait::Symmetric);
                    let is_trans = traits.contains(&RelTrait::Transitive);
                    loop {
                        let prev_len = set.len();
                        if is_sym {
                            let rev: Vec<Vec<String>> = set
                                .iter()
                                .filter(|t| t.len() == 2)
                                .map(|t| vec![t[1].clone(), t[0].clone()])
                                .collect();
                            set.extend(rev);
                        }
                        if is_trans {
                            let mut adj: HashMap<String, Vec<String>> = HashMap::new();
                            for t in set.iter() {
                                if t.len() == 2 {
                                    adj.entry(t[0].clone()).or_default().push(t[1].clone());
                                }
                            }
                            let snapshot: Vec<Vec<String>> = set.iter().cloned().collect();
                            for t in snapshot {
                                if t.len() == 2 {
                                    if let Some(nexts) = adj.get(&t[1]) {
                                        for c in nexts {
                                            set.insert(vec![t[0].clone(), c.clone()]);
                                        }
                                    }
                                }
                            }
                        }
                        if set.len() == prev_len {
                            break;
                        }
                    }
                }

                if next_actions != self.action_cache {
                    self.action_cache = next_actions;
                    changed = true;
                }
            }

            if !changed {
                break;
            }
        }

        // 4. Verify all invariants & composition constraints
        self.verify_constraints()?;
        self.dirty = false;
        Ok(())
    }

    fn verify_constraints(&self) -> Result<(), Diagnostic> {
        // 4a. Check `target = expr` constraints (e.g., `employee = not employer`)
        for c in &self.constraints {
            for e in &self.entities {
                if self.entity_matches(e, &c.target) {
                    let ok = self.eval_closed(&c.expr, &HashMap::new(), Some(e))?;
                    if !ok {
                        return Err(Diagnostic::contradiction(
                            format!(
                                "logical contradiction: `{e}` is `{}`, which violates rule `{} = {}`",
                                c.target, c.target, c.expr
                            ),
                            c.span,
                        ));
                    }
                }
            }
        }

        // 4b. Check explicit composite assignments claiming a `compose_rule` label
        for (rule_name, (parts, span)) in &self.compose_rules {
            for (ent, comps) in &self.components {
                let explicitly_labeled = self
                    .direct_parents
                    .get(ent)
                    .map_or(false, |ps| ps.contains(rule_name));
                if explicitly_labeled && !self.matches_composition(comps, parts) {
                    let rule_desc: Vec<String> = parts
                        .iter()
                        .map(|p| {
                            if p.distinct {
                                format!("distinct {}", p.label)
                            } else {
                                p.label.clone()
                            }
                        })
                        .collect();
                    return Err(Diagnostic::contradiction(
                        format!(
                            "logical contradiction: `{ent}` (`{}`) violates composition rule `{rule_name} = {}`",
                            comps.join(" + "),
                            rule_desc.join(" + ")
                        ),
                        *span,
                    ));
                }
            }
        }

        Ok(())
    }

    fn matches_composition(&self, comps: &[String], parts: &[ComposePart]) -> bool {
        if comps.len() != parts.len() {
            return false;
        }
        let mut used = vec![false; comps.len()];
        let mut chosen: Vec<&str> = Vec::with_capacity(parts.len());
        self.match_comp_rec(comps, parts, 0, &mut used, &mut chosen)
    }

    fn match_comp_rec<'a>(
        &self,
        comps: &'a [String],
        parts: &[ComposePart],
        idx: usize,
        used: &mut [bool],
        chosen: &mut Vec<&'a str>,
    ) -> bool {
        if idx == parts.len() {
            for (i, part) in parts.iter().enumerate() {
                if part.distinct {
                    for (j, other) in chosen.iter().enumerate() {
                        if i != j && chosen[i] == *other {
                            return false;
                        }
                    }
                }
            }
            return true;
        }

        for c_idx in 0..comps.len() {
            if used[c_idx] {
                continue;
            }
            let cand = &comps[c_idx];
            if self.entity_matches(cand, &parts[idx].label) {
                used[c_idx] = true;
                chosen.push(cand.as_str());
                if self.match_comp_rec(comps, parts, idx + 1, used, chosen) {
                    return true;
                }
                chosen.pop();
                used[c_idx] = false;
            }
        }
        false
    }

    fn generate_possible_combinations(&self, parts: &[ComposePart]) -> Vec<Vec<String>> {
        let non_leaf: HashSet<&str> = self
            .direct_parents
            .values()
            .flatten()
            .map(|s| s.as_str())
            .collect();
        let domain: Vec<String> = self
            .domain_entities()
            .into_iter()
            .filter(|e| !non_leaf.contains(e.as_str()))
            .collect();
        let mut results: Vec<Vec<String>> = Vec::new();
        let mut seen_canonical: HashSet<Vec<String>> = HashSet::new();
        let mut current = Vec::with_capacity(parts.len());
        self.gen_combos_rec(
            &domain,
            parts,
            0,
            &mut current,
            &mut seen_canonical,
            &mut results,
        );
        results
    }

    fn gen_combos_rec(
        &self,
        domain: &[String],
        parts: &[ComposePart],
        idx: usize,
        current: &mut Vec<String>,
        seen_canonical: &mut HashSet<Vec<String>>,
        results: &mut Vec<Vec<String>>,
    ) {
        if idx == parts.len() {
            for (i, part) in parts.iter().enumerate() {
                if part.distinct {
                    for (j, other) in current.iter().enumerate() {
                        if i != j && &current[i] == other {
                            return;
                        }
                    }
                }
            }
            let mut canonical = current.clone();
            canonical.sort();
            if seen_canonical.insert(canonical) {
                results.push(current.clone());
            }
            return;
        }

        for cand in domain {
            if self.entity_matches(cand, &parts[idx].label) {
                current.push(cand.clone());
                self.gen_combos_rec(domain, parts, idx + 1, current, seen_canonical, results);
                current.pop();
            }
        }
    }

    // ---- Core Semantic Predicates ----

    pub fn domain_entities(&self) -> Vec<String> {
        if !self.variables.is_empty() {
            self.variables.clone()
        } else {
            self.entities.clone()
        }
    }

    pub fn domain_for(&self, domain_opt: Option<&str>) -> Vec<String> {
        let Some(dom) = domain_opt else {
            return self.domain_entities();
        };
        if let Some(members) = self.named_sets.get(dom) {
            return members.clone();
        }
        self.domain_entities()
            .into_iter()
            .filter(|e| self.entity_matches(e, dom))
            .collect()
    }

    pub fn entity_matches(&self, subject: &str, target: &str) -> bool {
        if subject == target {
            return true;
        }
        if let Some(members) = self.named_sets.get(target) {
            if members
                .iter()
                .any(|m| m == subject || self.entity_matches(subject, m))
            {
                return true;
            }
        }
        self.lineage
            .get(subject)
            .map_or(false, |lin| lin.contains(target))
    }

    fn rank_in_group(&self, entity: &str, group: &OrderingGroup) -> Option<usize> {
        if let Some(&r) = group.ranks.get(entity) {
            return Some(r);
        }
        let mut queue = VecDeque::new();
        let mut visited = HashSet::new();
        queue.push_back((entity, 0usize));
        visited.insert(entity);

        let mut found_dist: Option<usize> = None;
        let mut found_ranks: HashSet<usize> = HashSet::new();

        while let Some((cur, dist)) = queue.pop_front() {
            if let Some(fd) = found_dist {
                if dist > fd {
                    break;
                }
            }
            if dist > 0 {
                if let Some(&r) = group.ranks.get(cur) {
                    found_dist = Some(dist);
                    found_ranks.insert(r);
                    continue;
                }
            }
            if let Some(parents) = self.direct_parents.get(cur) {
                for p in parents {
                    if visited.insert(p.as_str()) {
                        queue.push_back((p.as_str(), dist + 1));
                    }
                }
            }
        }

        if found_ranks.len() == 1 {
            found_ranks.into_iter().next()
        } else {
            None
        }
    }

    fn compare_ranks(
        &self,
        left: &str,
        right: &str,
        op: CmpOp,
    ) -> Option<(bool, usize, usize, usize)> {
        let mut last_tie: Option<(usize, usize)> = None;
        for (g_idx, group) in self.orderings.iter().enumerate() {
            if let (Some(rl), Some(rr)) = (
                self.rank_in_group(left, group),
                self.rank_in_group(right, group),
            ) {
                if rl != rr {
                    let res = match op {
                        CmpOp::Lt => rl < rr,
                        CmpOp::Gt => rl > rr,
                        CmpOp::LtEq => rl <= rr,
                        CmpOp::GtEq => rl >= rr,
                        _ => unreachable!(),
                    };
                    return Some((res, g_idx, rl, rr));
                } else {
                    last_tie = Some((g_idx, rl));
                }
            }
        }
        if let Some((g_idx, r)) = last_tie {
            let res = matches!(op, CmpOp::LtEq | CmpOp::GtEq);
            Some((res, g_idx, r, r))
        } else {
            None
        }
    }

    fn eval_comparison(&self, op: CmpOp, left: &str, right: &str) -> bool {
        match op {
            CmpOp::Eq | CmpOp::In => self.entity_matches(left, right),
            CmpOp::NotEq | CmpOp::NotIn => !self.entity_matches(left, right),
            CmpOp::Lt | CmpOp::Gt | CmpOp::LtEq | CmpOp::GtEq => self
                .compare_ranks(left, right, op)
                .map_or(false, |(res, _, _, _)| res),
        }
    }

    fn eval_action(&self, name: &str, args: &[String]) -> Result<bool, Diagnostic> {
        if let Some(sol) = &self.active_solve {
            if sol.action == name && args.len() == 2 && sol.pure_mapping {
                if let Some(val) = sol.assigned.get(&args[0]) {
                    return Ok(val == &args[1]);
                }
            }
        }
        let key = (name.to_string(), args.len());
        if let Some(cache) = self.action_cache.get(&key) {
            if cache.contains(args) {
                return Ok(true);
            }
        }
        let mut active_stack = HashSet::new();
        self.eval_action_on_demand(name, args, &mut active_stack)
    }

    fn eval_action_on_demand(
        &self,
        name: &str,
        args: &[String],
        active_stack: &mut HashSet<(String, Vec<String>)>,
    ) -> Result<bool, Diagnostic> {
        if let Some(sol) = &self.active_solve {
            if sol.action == name && args.len() == 2 {
                if let Some(val) = sol.assigned.get(&args[0]) {
                    if val == &args[1] {
                        return Ok(true);
                    }
                    if sol.pure_mapping {
                        return Ok(false);
                    }
                }
            }
        }

        let key = (name.to_string(), args.len());
        if let Some(cache) = self.action_cache.get(&key) {
            if cache.contains(args) {
                return Ok(true);
            }
        }
        if !self.dirty && self.active_solve.is_none() {
            let dom_set = &self.variable_set;
            let all_in_dom = if !dom_set.is_empty() {
                args.iter().all(|a| dom_set.contains(a))
            } else {
                args.iter().all(|a| self.entity_set.contains(a))
            };
            let dom_len = if !self.variables.is_empty() {
                self.variables.len()
            } else {
                self.entities.len()
            };
            if all_in_dom && dom_len.saturating_pow(args.len() as u32) <= 25_000 {
                return Ok(false);
            }
        }

        if self.dirty {
            let dom_len = if !self.variables.is_empty() {
                self.variables.len()
            } else {
                self.entities.len()
            };
            if dom_len.saturating_pow(args.len() as u32) <= 25_000 {
                return Ok(false);
            }
        }

        let call_sig = (name.to_string(), args.to_vec());
        if !active_stack.insert(call_sig.clone()) {
            return Ok(false);
        }

        let mut matched = false;
        if let Some(rules) = self.action_rules.get(&key) {
            for rule in rules {
                let mut env = HashMap::with_capacity(args.len());
                for (p, v) in rule.params.iter().zip(args.iter()) {
                    env.insert(p.clone(), v.clone());
                }
                if self.eval_closed_with_stack(&rule.body, &env, None, active_stack)? {
                    matched = true;
                    break;
                }
            }
        }

        active_stack.remove(&call_sig);
        Ok(matched)
    }

    // ---- Expression Evaluation (with Existential Variable Search!) ----

    fn eval_closed(
        &self,
        expr: &Expr,
        env: &HashMap<String, String>,
        subject: Option<&str>,
    ) -> Result<bool, Diagnostic> {
        let mut stack = HashSet::new();
        self.eval_closed_with_stack(expr, env, subject, &mut stack)
    }

    fn eval_closed_with_stack(
        &self,
        expr: &Expr,
        env: &HashMap<String, String>,
        subject: Option<&str>,
        active_stack: &mut HashSet<(String, Vec<String>)>,
    ) -> Result<bool, Diagnostic> {
        let mut existentials = Vec::new();
        let mut seen = HashSet::new();
        self.collect_existentials(expr, env, &mut existentials, &mut seen);

        if !existentials.is_empty() {
            let domain = self.domain_entities();
            let mut ext_env = env.clone();
            return self.solve_existentials(
                expr,
                &existentials,
                0,
                &domain,
                &mut ext_env,
                subject,
                active_stack,
            );
        }

        self.eval_ground(expr, env, subject, active_stack)
    }

    fn collect_existentials(
        &self,
        expr: &Expr,
        env: &HashMap<String, String>,
        out: &mut Vec<String>,
        seen: &mut HashSet<String>,
    ) {
        let mut check_sym = |s: &str, idx_counter: &mut usize| {
            if !env.contains_key(s) && self.is_logic_var_candidate(s) {
                let key = if s == "_" {
                    *idx_counter += 1;
                    format!("__wild_{}", *idx_counter)
                } else {
                    s.to_string()
                };
                if seen.insert(key.clone()) && s != "_" {
                    out.push(key);
                }
            }
        };
        let mut dummy = 0;
        match expr {
            Expr::Ident(_, _) | Expr::SubjectOrder { .. } | Expr::Contradicts { .. } => {}
            Expr::Not(..) => {}
            Expr::Binary { op, left, right, .. } => match op {
                LogicOp::And => {
                    self.collect_existentials(left, env, out, seen);
                    self.collect_existentials(right, env, out, seen);
                }
                _ => {}
            },
            Expr::Compare { left, right, .. } => {
                check_sym(left, &mut dummy);
                check_sym(right, &mut dummy);
            }
            Expr::Distinct { args, .. } | Expr::ActionCall { args, .. } => {
                for a in args {
                    check_sym(a, &mut dummy);
                }
            }
            Expr::Quantifier { .. } => {}
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn solve_existentials(
        &self,
        expr: &Expr,
        vars: &[String],
        idx: usize,
        domain: &[String],
        env: &mut HashMap<String, String>,
        subject: Option<&str>,
        active_stack: &mut HashSet<(String, Vec<String>)>,
    ) -> Result<bool, Diagnostic> {
        if idx == vars.len() {
            return self.eval_ground(expr, env, subject, active_stack);
        }
        let var = &vars[idx];
        for cand in domain {
            env.insert(var.clone(), cand.clone());
            if self.eval_partial(expr, env, subject) != Some(false) {
                if self.solve_existentials(
                    expr,
                    vars,
                    idx + 1,
                    domain,
                    env,
                    subject,
                    active_stack,
                )? {
                    env.remove(var);
                    return Ok(true);
                }
            }
        }
        env.remove(var);
        Ok(false)
    }

    fn resolve<'a>(&self, sym: &'a str, env: &'a HashMap<String, String>) -> &'a str {
        env.get(sym).map(|s| s.as_str()).unwrap_or(sym)
    }

    fn eval_ground(
        &self,
        expr: &Expr,
        env: &HashMap<String, String>,
        subject: Option<&str>,
        active_stack: &mut HashSet<(String, Vec<String>)>,
    ) -> Result<bool, Diagnostic> {
        match expr {
            Expr::Ident(name, span) => {
                let Some(subj) = subject else {
                    return Err(Diagnostic::new(
                        format!("bare symbol `{name}` requires a subject"),
                        *span,
                    ));
                };
                Ok(self.entity_matches(subj, name))
            }
            Expr::SubjectOrder { op, right, span } => {
                let Some(subj) = subject else {
                    return Err(Diagnostic::new(
                        "ordering expression requires a subject",
                        *span,
                    ));
                };
                Ok(self.eval_comparison(*op, subj, right))
            }
            Expr::Not(inner, _) => {
                let val = self.eval_closed_with_stack(inner, env, subject, active_stack)?;
                Ok(!val)
            }
            Expr::Binary {
                op, left, right, ..
            } => match op {
                LogicOp::And => {
                    if !self.eval_closed_with_stack(left, env, subject, active_stack)? {
                        return Ok(false);
                    }
                    self.eval_closed_with_stack(right, env, subject, active_stack)
                }
                LogicOp::Or => {
                    if self.eval_closed_with_stack(left, env, subject, active_stack)? {
                        return Ok(true);
                    }
                    self.eval_closed_with_stack(right, env, subject, active_stack)
                }
                LogicOp::Xor => {
                    let l = self.eval_closed_with_stack(left, env, subject, active_stack)?;
                    let r = self.eval_closed_with_stack(right, env, subject, active_stack)?;
                    Ok(l ^ r)
                }
                LogicOp::Implies => {
                    if !self.eval_closed_with_stack(left, env, subject, active_stack)? {
                        return Ok(true);
                    }
                    self.eval_closed_with_stack(right, env, subject, active_stack)
                }
            },
            Expr::Compare {
                op, left, right, ..
            } => {
                if left == "_" || right == "_" {
                    let domain = self.domain_entities();
                    let l_cands: Vec<&str> = if left == "_" {
                        domain.iter().map(|s| s.as_str()).collect()
                    } else {
                        vec![self.resolve(left, env)]
                    };
                    let r_cands: Vec<&str> = if right == "_" {
                        domain.iter().map(|s| s.as_str()).collect()
                    } else {
                        vec![self.resolve(right, env)]
                    };
                    for l in &l_cands {
                        for r in &r_cands {
                            if self.eval_comparison(*op, l, r) {
                                return Ok(true);
                            }
                        }
                    }
                    return Ok(false);
                }
                let l = self.resolve(left, env);
                let r = self.resolve(right, env);
                Ok(self.eval_comparison(*op, l, r))
            }
            Expr::Distinct { args, .. } => {
                let mut seen = HashSet::with_capacity(args.len());
                for a in args {
                    let resolved = self.resolve(a, env);
                    if !seen.insert(resolved) {
                        return Ok(false);
                    }
                }
                Ok(true)
            }
            Expr::ActionCall { name, args, .. } => {
                if args.iter().any(|a| a == "_") {
                    let domain = self.domain_entities();
                    let slots: Vec<Vec<String>> = args
                        .iter()
                        .map(|a| {
                            if a == "_" {
                                domain.clone()
                            } else {
                                vec![self.resolve(a, env).to_string()]
                            }
                        })
                        .collect();
                    for tup in cartesian_product(&slots) {
                        if self.eval_action_on_demand(name, &tup, active_stack)? {
                            return Ok(true);
                        }
                    }
                    return Ok(false);
                }
                let resolved: Vec<String> = args
                    .iter()
                    .map(|a| self.resolve(a, env).to_string())
                    .collect();
                self.eval_action_on_demand(name, &resolved, active_stack)
            }
            Expr::Quantifier {
                kind,
                var,
                domain,
                body,
                ..
            } => {
                let cands = self.domain_for(domain.as_deref());
                let mut q_env = env.clone();
                match kind {
                    QuantKind::All => {
                        for c in cands {
                            q_env.insert(var.clone(), c);
                            if !self.eval_closed_with_stack(body, &q_env, subject, active_stack)? {
                                return Ok(false);
                            }
                        }
                        Ok(true)
                    }
                    QuantKind::Any => {
                        for c in cands {
                            q_env.insert(var.clone(), c);
                            if self.eval_closed_with_stack(body, &q_env, subject, active_stack)? {
                                return Ok(true);
                            }
                        }
                        Ok(false)
                    }
                    QuantKind::No => {
                        for c in cands {
                            q_env.insert(var.clone(), c);
                            if self.eval_closed_with_stack(body, &q_env, subject, active_stack)? {
                                return Ok(false);
                            }
                        }
                        Ok(true)
                    }
                    QuantKind::One => {
                        let mut matches = 0usize;
                        for c in cands {
                            q_env.insert(var.clone(), c);
                            if self.eval_closed_with_stack(body, &q_env, subject, active_stack)? {
                                matches += 1;
                                if matches > 1 {
                                    return Ok(false);
                                }
                            }
                        }
                        Ok(matches == 1)
                    }
                }
            }
            Expr::Contradicts { stmts, .. } => {
                let mut fork = self.clone();
                fork.active_solve = None;
                let sub_stmts: Vec<Stmt> = stmts
                    .iter()
                    .map(|s| self.substitute_stmt(s, env))
                    .collect();
                match fork.execute_program(&sub_stmts) {
                    Ok(_) => Ok(false),
                    Err(diag) if diag.is_contradiction => Ok(true),
                    Err(other) => Err(other),
                }
            }
        }
    }

    // ---- 3-Valued Kleene Partial Evaluator for Early Pruning in CSP / `find` / `solve` ----

    fn is_bound_or_const(&self, sym: &str, env: &HashMap<String, String>) -> bool {
        env.contains_key(sym) || self.is_known_symbol(sym)
    }

    fn eval_partial(
        &self,
        expr: &Expr,
        env: &HashMap<String, String>,
        subject: Option<&str>,
    ) -> Option<bool> {
        match expr {
            Expr::Ident(name, _) => subject.map(|s| self.entity_matches(s, name)),
            Expr::SubjectOrder { op, right, .. } => {
                subject.map(|s| self.eval_comparison(*op, s, right))
            }
            Expr::Not(inner, _) => self.eval_partial(inner, env, subject).map(|b| !b),
            Expr::Binary {
                op, left, right, ..
            } => {
                let l = self.eval_partial(left, env, subject);
                let r = self.eval_partial(right, env, subject);
                match op {
                    LogicOp::And => match (l, r) {
                        (Some(false), _) | (_, Some(false)) => Some(false),
                        (Some(true), Some(true)) => Some(true),
                        _ => None,
                    },
                    LogicOp::Or => match (l, r) {
                        (Some(true), _) | (_, Some(true)) => Some(true),
                        (Some(false), Some(false)) => Some(false),
                        _ => None,
                    },
                    LogicOp::Xor => match (l, r) {
                        (Some(a), Some(b)) => Some(a ^ b),
                        _ => None,
                    },
                    LogicOp::Implies => match (l, r) {
                        (Some(false), _) | (_, Some(true)) => Some(true),
                        (Some(true), Some(false)) => Some(false),
                        _ => None,
                    },
                }
            }
            Expr::Compare {
                op, left, right, ..
            } => {
                if left == "_" || right == "_" {
                    return None;
                }
                if self.is_bound_or_const(left, env) && self.is_bound_or_const(right, env) {
                    let l = self.resolve(left, env);
                    let r = self.resolve(right, env);
                    Some(self.eval_comparison(*op, l, r))
                } else {
                    None
                }
            }
            Expr::Distinct { args, .. } => {
                let mut seen = HashSet::new();
                let mut all_bound = true;
                for a in args {
                    if a != "_" && self.is_bound_or_const(a, env) {
                        let resolved = self.resolve(a, env);
                        if !seen.insert(resolved) {
                            return Some(false);
                        }
                    } else {
                        all_bound = false;
                    }
                }
                if all_bound {
                    Some(true)
                } else {
                    None
                }
            }
            Expr::ActionCall { name, args, .. } => {
                if args.iter().all(|a| a != "_" && self.is_bound_or_const(a, env)) {
                    let resolved: Vec<String> = args
                        .iter()
                        .map(|a| self.resolve(a, env).to_string())
                        .collect();

                    if let Some(sol) = &self.active_solve {
                        if sol.action == *name && resolved.len() == 2 {
                            let x = &resolved[0];
                            let y = &resolved[1];
                            if let Some(val) = sol.assigned.get(x) {
                                if val == y {
                                    return Some(true);
                                }
                                if sol.pure_mapping {
                                    return Some(false);
                                }
                                return None;
                            }
                            if sol.pure_mapping {
                                if !sol.domain_set.contains(x) {
                                    let key = (name.clone(), 2);
                                    return Some(
                                        self.action_cache
                                            .get(&key)
                                            .map_or(false, |s| s.contains(&resolved)),
                                    );
                                }
                                if !sol.codomain_set.contains(y) {
                                    return Some(false);
                                }
                                if sol.distinct_target && sol.used_targets.contains(y) {
                                    return Some(false);
                                }
                            }
                            return None;
                        }
                    }

                    let key = (name.clone(), resolved.len());
                    if !self.dirty && self.active_solve.is_none() {
                        self.eval_action(name, &resolved).ok()
                    } else if self.dirty {
                        Some(
                            self.action_cache
                                .get(&key)
                                .map_or(false, |s| s.contains(&resolved)),
                        )
                    } else if self
                        .action_rules
                        .get(&key)
                        .map_or(true, |r| r.is_empty())
                    {
                        // During `solve`, non-rule ground actions are exact in `action_cache`
                        Some(
                            self.action_cache
                                .get(&key)
                                .map_or(false, |s| s.contains(&resolved)),
                        )
                    } else {
                        None
                    }
                } else {
                    None
                }
            }
            Expr::Quantifier {
                kind,
                var,
                domain,
                body,
                ..
            } => {
                let cands = self.domain_for(domain.as_deref());
                let mut q_env = env.clone();
                match kind {
                    QuantKind::All => {
                        let mut all_true = true;
                        for c in cands {
                            q_env.insert(var.clone(), c);
                            match self.eval_partial(body, &q_env, subject) {
                                Some(false) => return Some(false),
                                Some(true) => {}
                                None => all_true = false,
                            }
                        }
                        if all_true {
                            Some(true)
                        } else {
                            None
                        }
                    }
                    QuantKind::Any => {
                        let mut all_false = true;
                        for c in cands {
                            q_env.insert(var.clone(), c);
                            match self.eval_partial(body, &q_env, subject) {
                                Some(true) => return Some(true),
                                Some(false) => {}
                                None => all_false = false,
                            }
                        }
                        if all_false {
                            Some(false)
                        } else {
                            None
                        }
                    }
                    QuantKind::No => {
                        let mut all_false = true;
                        for c in cands {
                            q_env.insert(var.clone(), c);
                            match self.eval_partial(body, &q_env, subject) {
                                Some(true) => return Some(false),
                                Some(false) => {}
                                None => all_false = false,
                            }
                        }
                        if all_false {
                            Some(true)
                        } else {
                            None
                        }
                    }
                    QuantKind::One => {
                        let mut true_count = 0usize;
                        let mut unknown_count = 0usize;
                        for c in cands {
                            q_env.insert(var.clone(), c);
                            match self.eval_partial(body, &q_env, subject) {
                                Some(true) => {
                                    true_count += 1;
                                    if true_count > 1 {
                                        return Some(false);
                                    }
                                }
                                Some(false) => {}
                                None => unknown_count += 1,
                            }
                        }
                        if true_count == 0 && unknown_count == 0 {
                            Some(false)
                        } else if true_count == 1 && unknown_count == 0 {
                            Some(true)
                        } else {
                            None
                        }
                    }
                }
            }
            Expr::Contradicts { .. } => None,
        }
    }

    // ---- Relational Constraint Solver (`solve`) ----

    fn solve_relation(&mut self, query: &SolveQuery) -> Result<ExecOutput, Diagnostic> {
        self.ensure_materialized()?;

        if !self.is_known_symbol(&query.domain) {
            return Err(self.unknown_symbol_error(&query.domain, query.span));
        }
        if !self.is_known_symbol(&query.codomain) {
            return Err(self.unknown_symbol_error(&query.codomain, query.span));
        }

        let dom_items = self.domain_for(Some(&query.domain));
        if dom_items.is_empty() {
            return Err(Diagnostic::new(
                format!("source domain `{}` in `solve` has no members", query.domain),
                query.span,
            ));
        }
        let cod_items = self.domain_for(Some(&query.codomain));
        if cod_items.is_empty() {
            return Err(Diagnostic::new(
                format!(
                    "target domain `{}` in `solve` has no members",
                    query.codomain
                ),
                query.span,
            ));
        }

        if query.distinct_target && cod_items.len() < dom_items.len() {
            return Ok(ExecOutput::SolveResults {
                action: query.action.clone(),
                domain: query.domain.clone(),
                codomain: query.codomain.clone(),
                pairs: None,
            });
        }

        let domain_set: HashSet<String> = dom_items.iter().cloned().collect();
        let codomain_set: HashSet<String> = cod_items.iter().cloned().collect();
        let pure_mapping = !self.action_traits.contains_key(&query.action)
            && self
                .action_rules
                .get(&(query.action.clone(), 2))
                .map_or(true, |r| r.is_empty());

        // Check pre-pinned ground facts on `(query.action, 2)`
        let mut candidates_per_item: HashMap<String, Vec<String>> = HashMap::new();
        let existing_facts = self
            .action_facts
            .get(&(query.action.clone(), 2))
            .cloned()
            .unwrap_or_default();

        for d in &dom_items {
            let pinned: Vec<String> = existing_facts
                .iter()
                .filter(|t| t.len() == 2 && &t[0] == d)
                .map(|t| t[1].clone())
                .collect();
            if pinned.is_empty() {
                candidates_per_item.insert(d.clone(), cod_items.clone());
            } else if pinned.len() == 1 && codomain_set.contains(&pinned[0]) {
                candidates_per_item.insert(d.clone(), pinned);
            } else {
                // Conflicting or out-of-codomain pre-existing facts
                return Ok(ExecOutput::SolveResults {
                    action: query.action.clone(),
                    domain: query.domain.clone(),
                    codomain: query.codomain.clone(),
                    pairs: None,
                });
            }
        }

        // Order variables with MRV (pinned / smaller candidate domains first!)
        let mut search_order = dom_items.clone();
        search_order.sort_by_key(|d| candidates_per_item.get(d).map_or(0, |v| v.len()));

        self.active_solve = Some(ActiveSolve {
            action: query.action.clone(),
            domain_set,
            codomain_set,
            distinct_target: query.distinct_target,
            pure_mapping,
            assigned: HashMap::with_capacity(dom_items.len()),
            used_targets: HashSet::with_capacity(dom_items.len()),
        });

        if let Some(cond) = &query.condition {
            if let Err(e) = self.validate_expr_symbols(cond, &HashSet::new(), false) {
                self.active_solve = None;
                return Err(e);
            }
        }

        let found = self.backtrack_solve(query, &search_order, &candidates_per_item, 0);
        let sol_state = self.active_solve.take().unwrap();

        match found {
            Ok(true) => {
                let ordered_pairs: Vec<(String, String)> = dom_items
                    .iter()
                    .map(|d| (d.clone(), sol_state.assigned.get(d).unwrap().clone()))
                    .collect();

                // Commit solved relation into the KB so downstream queries can inspect it!
                self.record_def(&query.action, query.span, DefKind::Action, false);
                let entry = self
                    .action_facts
                    .entry((query.action.clone(), 2))
                    .or_default();
                for (src, dst) in &ordered_pairs {
                    let tup = vec![src.clone(), dst.clone()];
                    if !entry.contains(&tup) {
                        entry.push(tup);
                    }
                }
                self.dirty = true;
                self.ensure_materialized()?;

                Ok(ExecOutput::SolveResults {
                    action: query.action.clone(),
                    domain: query.domain.clone(),
                    codomain: query.codomain.clone(),
                    pairs: Some(ordered_pairs),
                })
            }
            Ok(false) => Ok(ExecOutput::SolveResults {
                action: query.action.clone(),
                domain: query.domain.clone(),
                codomain: query.codomain.clone(),
                pairs: None,
            }),
            Err(diag) => Err(diag),
        }
    }

    fn backtrack_solve(
        &mut self,
        query: &SolveQuery,
        search_order: &[String],
        candidates_per_item: &HashMap<String, Vec<String>>,
        idx: usize,
    ) -> Result<bool, Diagnostic> {
        if idx == search_order.len() {
            let pure = self.active_solve.as_ref().unwrap().pure_mapping
                && self.constraints.is_empty()
                && self.derived_concepts.is_empty()
                && self.action_rules.is_empty();

            if pure {
                return match &query.condition {
                    Some(cond) => self.eval_closed(cond, &HashMap::new(), None),
                    None => Ok(true),
                };
            }

            // Full KB materialization check when traits, derived rules, or global constraints exist
            let mut fork = self.clone();
            let assigned = fork.active_solve.take().unwrap().assigned;
            let entry = fork
                .action_facts
                .entry((query.action.clone(), 2))
                .or_default();
            for (src, dst) in &assigned {
                let tup = vec![src.clone(), dst.clone()];
                if !entry.contains(&tup) {
                    entry.push(tup);
                }
            }
            fork.dirty = true;
            return match fork.ensure_materialized() {
                Ok(()) => match &query.condition {
                    Some(cond) => fork.eval_closed(cond, &HashMap::new(), None),
                    None => Ok(true),
                },
                Err(diag) if diag.is_contradiction => Ok(false),
                Err(other) => Err(other),
            };
        }

        let src = &search_order[idx];
        let cands = &candidates_per_item[src];
        for dst in cands {
            {
                let sol = self.active_solve.as_mut().unwrap();
                if sol.distinct_target && sol.used_targets.contains(dst) {
                    continue;
                }
                sol.assigned.insert(src.clone(), dst.clone());
                if sol.distinct_target {
                    sol.used_targets.insert(dst.clone());
                }
            }

            let prune = query.condition.as_ref().map_or(false, |cond| {
                self.eval_partial(cond, &HashMap::new(), None) == Some(false)
            });

            if !prune && self.backtrack_solve(query, search_order, candidates_per_item, idx + 1)? {
                return Ok(true);
            }

            let sol = self.active_solve.as_mut().unwrap();
            sol.assigned.remove(src);
            if sol.distinct_target {
                sol.used_targets.remove(dst);
            }
        }
        Ok(false)
    }

    // ---- `find` Solver ----

    fn solve_find(&self, query: &FindQuery) -> Result<Vec<Vec<String>>, Diagnostic> {
        let mut bound = HashSet::new();
        for v in &query.vars {
            if !bound.insert(v.name.clone()) {
                return Err(Diagnostic::new(
                    format!("duplicate query variable `{}` in `find`", v.name),
                    query.span,
                ));
            }
            if let Some(dom) = &v.domain {
                if !self.is_known_symbol(dom) {
                    return Err(self.unknown_symbol_error(dom, query.span));
                }
            }
        }
        if let Some(cond) = &query.condition {
            self.validate_expr_symbols(cond, &bound, false)?;
        }

        let domains: Vec<Vec<String>> = query
            .vars
            .iter()
            .map(|v| self.domain_for(v.domain.as_deref()))
            .collect();

        let mut env = HashMap::with_capacity(query.vars.len());
        let mut results = Vec::new();
        self.search_find_rec(query, &domains, 0, &mut env, &mut results)?;
        Ok(results)
    }

    fn search_find_rec(
        &self,
        query: &FindQuery,
        domains: &[Vec<String>],
        idx: usize,
        env: &mut HashMap<String, String>,
        results: &mut Vec<Vec<String>>,
    ) -> Result<(), Diagnostic> {
        if idx == query.vars.len() {
            let ok = match &query.condition {
                Some(cond) => self.eval_closed(cond, env, None)?,
                None => true,
            };
            if ok {
                let row: Vec<String> = query
                    .vars
                    .iter()
                    .map(|v| env.get(&v.name).unwrap().clone())
                    .collect();
                results.push(row);
            }
            return Ok(());
        }

        let var_name = &query.vars[idx].name;
        for cand in &domains[idx] {
            env.insert(var_name.clone(), cand.clone());
            let prune = query
                .condition
                .as_ref()
                .map_or(false, |cond| self.eval_partial(cond, env, None) == Some(false));
            if !prune {
                self.search_find_rec(query, domains, idx + 1, env, results)?;
            }
        }
        env.remove(var_name);
        Ok(())
    }

    // ---- Proof Tree Generator (`explain`) ----

    fn explain_expr_rec(
        &self,
        expr: &Expr,
        env: &HashMap<String, String>,
        subject: Option<&str>,
        visited_actions: &mut HashSet<(String, Vec<String>)>,
    ) -> Result<Proof, Diagnostic> {
        match expr {
            Expr::Ident(name, _) => {
                let subj = subject.unwrap_or("?");
                let res = self.entity_matches(subj, name);
                Ok(Proof {
                    summary: format!("{subj} == {name} ({})", self.describe_match(subj, name, res)),
                    result: res,
                    children: Vec::new(),
                })
            }
            Expr::SubjectOrder { op, right, .. } => {
                let subj = subject.unwrap_or("?");
                Ok(self.explain_comparison(*op, subj, right))
            }
            Expr::Not(inner, _) => {
                let child = self.explain_expr_rec(inner, env, subject, visited_actions)?;
                let res = !child.result;
                Ok(Proof {
                    summary: format!("not ({})", self.substitute_expr_str(inner, env)),
                    result: res,
                    children: vec![child],
                })
            }
            Expr::Binary {
                op, left, right, ..
            } => {
                let lp = self.explain_expr_rec(left, env, subject, visited_actions)?;
                let rp = self.explain_expr_rec(right, env, subject, visited_actions)?;
                let res = match op {
                    LogicOp::And => lp.result && rp.result,
                    LogicOp::Or => lp.result || rp.result,
                    LogicOp::Xor => lp.result ^ rp.result,
                    LogicOp::Implies => !lp.result || rp.result,
                };
                Ok(Proof {
                    summary: self.substitute_expr_str(expr, env),
                    result: res,
                    children: vec![lp, rp],
                })
            }
            Expr::Compare {
                op, left, right, ..
            } => {
                let l = self.resolve(left, env);
                let r = self.resolve(right, env);
                Ok(self.explain_comparison(*op, l, r))
            }
            Expr::Distinct { args, .. } => {
                let resolved: Vec<&str> = args.iter().map(|a| self.resolve(a, env)).collect();
                let res = self.eval_closed(expr, env, subject)?;
                Ok(Proof {
                    summary: format!("distinct({})", resolved.join(", ")),
                    result: res,
                    children: Vec::new(),
                })
            }
            Expr::ActionCall { name, args, .. } => {
                let resolved: Vec<String> = args
                    .iter()
                    .map(|a| self.resolve(a, env).to_string())
                    .collect();
                let res = self.eval_action(name, &resolved)?;
                let summary = format!("{name}: {}", resolved.join(" -> "));

                let key = (name.clone(), resolved.len());
                if self
                    .action_facts
                    .get(&key)
                    .map_or(false, |facts| facts.contains(&resolved))
                {
                    return Ok(Proof {
                        summary: format!("{summary} (declared fact)"),
                        result: true,
                        children: Vec::new(),
                    });
                }

                // Check `symmetric` / `transitive` explanations on binary relations
                if res && resolved.len() == 2 {
                    if let Some(traits) = self.action_traits.get(name) {
                        let rev = vec![resolved[1].clone(), resolved[0].clone()];
                        if traits.contains(&RelTrait::Symmetric)
                            && self
                                .action_facts
                                .get(&key)
                                .map_or(false, |facts| facts.contains(&rev))
                        {
                            return Ok(Proof {
                                summary: format!(
                                    "{summary} (via symmetric `{name}: {} -> {}`)",
                                    rev[0], rev[1]
                                ),
                                result: true,
                                children: Vec::new(),
                            });
                        }
                        if traits.contains(&RelTrait::Transitive) {
                            if let Some(cached) = self.action_cache.get(&key) {
                                for mid in self.domain_entities() {
                                    if mid != resolved[0]
                                        && mid != resolved[1]
                                        && cached.contains(&vec![resolved[0].clone(), mid.clone()])
                                        && cached.contains(&vec![mid.clone(), resolved[1].clone()])
                                    {
                                        return Ok(Proof {
                                            summary: format!(
                                                "{summary} (via transitive `{}` -> `{mid}` -> `{}`)",
                                                resolved[0], resolved[1]
                                            ),
                                            result: true,
                                            children: Vec::new(),
                                        });
                                    }
                                }
                            }
                        }
                    }
                }

                let call_sig = (name.clone(), resolved.clone());
                if !visited_actions.insert(call_sig.clone()) {
                    return Ok(Proof {
                        summary,
                        result: res,
                        children: Vec::new(),
                    });
                }

                let mut children = Vec::new();
                if let Some(rules) = self.action_rules.get(&key) {
                    for rule in rules {
                        let mut rule_env = HashMap::new();
                        for (p, v) in rule.params.iter().zip(resolved.iter()) {
                            rule_env.insert(p.clone(), v.clone());
                        }
                        let mut existentials = Vec::new();
                        let mut seen = HashSet::new();
                        self.collect_existentials(&rule.body, &rule_env, &mut existentials, &mut seen);
                        if existentials.is_empty() {
                            let sub =
                                self.explain_expr_rec(&rule.body, &rule_env, None, visited_actions)?;
                            if !res || sub.result {
                                children.push(sub);
                                if res {
                                    break;
                                }
                            }
                        } else if res {
                            // Find concrete existential witness for explanation!
                            let domain = self.domain_entities();
                            if let Some(wit_env) =
                                self.find_witness_env(&rule.body, &existentials, 0, &domain, &mut rule_env)?
                            {
                                let wit_desc: Vec<String> = existentials
                                    .iter()
                                    .filter_map(|v| wit_env.get(v).map(|val| format!("{v} = {val}")))
                                    .collect();
                                let mut sub = self.explain_expr_rec(
                                    &rule.body,
                                    &wit_env,
                                    None,
                                    visited_actions,
                                )?;
                                sub.summary =
                                    format!("{} [witness {}]", sub.summary, wit_desc.join(", "));
                                children.push(sub);
                                break;
                            }
                        }
                    }
                }

                visited_actions.remove(&call_sig);
                Ok(Proof {
                    summary,
                    result: res,
                    children,
                })
            }
            Expr::Quantifier {
                kind,
                var,
                domain,
                body,
                ..
            } => {
                let res = self.eval_closed(expr, env, subject)?;
                let cands = self.domain_for(domain.as_deref());
                let mut q_env = env.clone();
                let mut children = Vec::new();

                match (kind, res) {
                    (QuantKind::All, false) => {
                        for c in cands {
                            q_env.insert(var.clone(), c.clone());
                            if !self.eval_closed(body, &q_env, subject)? {
                                let mut sub =
                                    self.explain_expr_rec(body, &q_env, subject, visited_actions)?;
                                sub.summary = format!("counterexample {var} = {c}: {}", sub.summary);
                                children.push(sub);
                                break;
                            }
                        }
                    }
                    (QuantKind::Any, true) | (QuantKind::One, true) => {
                        for c in cands {
                            q_env.insert(var.clone(), c.clone());
                            if self.eval_closed(body, &q_env, subject)? {
                                let mut sub =
                                    self.explain_expr_rec(body, &q_env, subject, visited_actions)?;
                                sub.summary = format!("witness {var} = {c}: {}", sub.summary);
                                children.push(sub);
                                break;
                            }
                        }
                    }
                    (QuantKind::No, false) => {
                        for c in cands {
                            q_env.insert(var.clone(), c.clone());
                            if self.eval_closed(body, &q_env, subject)? {
                                let mut sub =
                                    self.explain_expr_rec(body, &q_env, subject, visited_actions)?;
                                sub.summary = format!("violation {var} = {c}: {}", sub.summary);
                                children.push(sub);
                                break;
                            }
                        }
                    }
                    _ => {}
                }

                Ok(Proof {
                    summary: self.substitute_expr_str(expr, env),
                    result: res,
                    children,
                })
            }
            Expr::Contradicts { stmts, .. } => {
                let mut fork = self.clone();
                fork.active_solve = None;
                let sub_stmts: Vec<Stmt> = stmts
                    .iter()
                    .map(|s| self.substitute_stmt(s, env))
                    .collect();
                match fork.execute_program(&sub_stmts) {
                    Ok(_) => Ok(Proof {
                        summary: "contradicts { ... } (consistent — all constraints held)".into(),
                        result: false,
                        children: Vec::new(),
                    }),
                    Err(diag) if diag.is_contradiction => Ok(Proof {
                        summary: format!("contradicts {{ ... }} ({})", diag.message),
                        result: true,
                        children: Vec::new(),
                    }),
                    Err(other) => Err(other),
                }
            }
        }
    }

    fn find_witness_env(
        &self,
        expr: &Expr,
        vars: &[String],
        idx: usize,
        domain: &[String],
        env: &mut HashMap<String, String>,
    ) -> Result<Option<HashMap<String, String>>, Diagnostic> {
        if idx == vars.len() {
            if self.eval_closed(expr, env, None)? {
                return Ok(Some(env.clone()));
            }
            return Ok(None);
        }
        let var = &vars[idx];
        for cand in domain {
            env.insert(var.clone(), cand.clone());
            if self.eval_partial(expr, env, None) != Some(false) {
                if let Some(found) = self.find_witness_env(expr, vars, idx + 1, domain, env)? {
                    env.remove(var);
                    return Ok(Some(found));
                }
            }
        }
        env.remove(var);
        Ok(None)
    }

    fn explain_comparison(&self, op: CmpOp, left: &str, right: &str) -> Proof {
        let res = self.eval_comparison(op, left, right);
        let detail = match op {
            CmpOp::Eq | CmpOp::In => self.describe_match(left, right, res),
            CmpOp::NotEq | CmpOp::NotIn => self.describe_match(left, right, !res),
            CmpOp::Lt | CmpOp::Gt | CmpOp::LtEq | CmpOp::GtEq => {
                if let Some((_, g_idx, rl, rr)) = self.compare_ranks(left, right, op) {
                    let grp = &self.orderings[g_idx];
                    format!(
                        "rank {} vs rank {} in [{}]",
                        rl + 1,
                        rr + 1,
                        grp.items.join(" < ")
                    )
                } else {
                    "no shared `[ ... ]` ordering".to_string()
                }
            }
        };
        Proof {
            summary: format!("{left} {op} {right} ({detail})"),
            result: res,
            children: Vec::new(),
        }
    }

    fn describe_match(&self, left: &str, right: &str, matched: bool) -> String {
        if left == right {
            return "identical symbol".to_string();
        }
        if let Some(members) = self.named_sets.get(right) {
            if matched {
                return format!("`{left}` is in set `{right}` = {{ {} }}", members.join(", "));
            } else {
                return format!(
                    "`{left}` not in set `{right}` = {{ {} }}",
                    members.join(", ")
                );
            }
        }
        if matched {
            if let Some(chain) = self.find_lineage_path(left, right) {
                format!("via {}", chain.join(" <- "))
            } else if let Some(comps) = self.components.get(left) {
                for rule_name in self.compose_rules.keys() {
                    if self.entity_matches(left, rule_name) {
                        if rule_name == right {
                            return format!(
                                "composed of `{}` matching `{rule_name}`",
                                comps.join(" + ")
                            );
                        } else if let Some(chain) = self.find_lineage_path(rule_name, right) {
                            return format!(
                                "composed of `{}` => {}",
                                comps.join(" + "),
                                chain.join(" <- ")
                            );
                        }
                    }
                }
                format!("`{left}` satisfies derived rule `{right}`")
            } else {
                format!("`{left}` satisfies derived rule `{right}`")
            }
        } else {
            let mut labels: Vec<&str> = self
                .lineage
                .get(left)
                .map(|s| s.iter().map(|x| x.as_str()).collect())
                .unwrap_or_else(|| vec![left]);
            labels.sort_unstable();
            format!("`{left}` carries {{{}}}", labels.join(", "))
        }
    }

    fn find_lineage_path(&self, start: &str, target: &str) -> Option<Vec<String>> {
        let mut queue = VecDeque::new();
        let mut visited = HashSet::new();
        queue.push_back(vec![start.to_string()]);
        visited.insert(start.to_string());

        while let Some(path) = queue.pop_front() {
            let cur = path.last().unwrap();
            if cur == target {
                return Some(path);
            }
            if let Some(parents) = self.direct_parents.get(cur) {
                for p in parents {
                    if visited.insert(p.clone()) {
                        let mut next = path.clone();
                        next.push(p.clone());
                        queue.push_back(next);
                    }
                }
            }
        }
        None
    }

    fn substitute_expr_str(&self, expr: &Expr, env: &HashMap<String, String>) -> String {
        match expr {
            Expr::Ident(n, _) => self.resolve(n, env).to_string(),
            Expr::Not(inner, _) => format!("not ({})", self.substitute_expr_str(inner, env)),
            Expr::Binary {
                op, left, right, ..
            } => format!(
                "({} {op} {})",
                self.substitute_expr_str(left, env),
                self.substitute_expr_str(right, env)
            ),
            Expr::Compare {
                op, left, right, ..
            } => format!("{} {op} {}", self.resolve(left, env), self.resolve(right, env)),
            Expr::SubjectOrder { op, right, .. } => {
                format!("{op} {}", self.resolve(right, env))
            }
            Expr::Distinct { args, .. } => {
                let r: Vec<&str> = args.iter().map(|a| self.resolve(a, env)).collect();
                format!("distinct({})", r.join(", "))
            }
            Expr::ActionCall { name, args, .. } => {
                let r: Vec<&str> = args.iter().map(|a| self.resolve(a, env)).collect();
                format!("{name}: {}", r.join(" -> "))
            }
            Expr::Quantifier {
                kind,
                var,
                domain,
                body,
                ..
            } => {
                if let Some(d) = domain {
                    format!("{kind} {var} in {d}: {}", self.substitute_expr_str(body, env))
                } else {
                    format!("{kind} {var}: {}", self.substitute_expr_str(body, env))
                }
            }
            Expr::Contradicts { stmts, .. } => format!(
                "contradicts {{ {} statement{} }}",
                stmts.len(),
                if stmts.len() == 1 { "" } else { "s" }
            ),
        }
    }

    // ---- Knowledge Base Summary, JSON, Mermaid & DOT Exporters ----

    pub fn format_summary(&mut self) -> Result<String, Diagnostic> {
        self.ensure_materialized()?;
        let mut out = String::new();

        let mut data_list: Vec<&str> = self.raw_data.iter().map(|s| s.as_str()).collect();
        data_list.sort_by_key(|s| self.entities.iter().position(|e| e == s).unwrap_or(0));
        if !data_list.is_empty() {
            out.push_str(&format!("Data: {}\n", data_list.join(", ")));
        }

        if !self.variables.is_empty() {
            out.push_str("\nVariables:\n");
            for v in &self.variables {
                let mut tags: Vec<&str> = self
                    .lineage
                    .get(v)
                    .map(|set| {
                        set.iter()
                            .filter(|t| t.as_str() != v.as_str())
                            .map(|s| s.as_str())
                            .collect()
                    })
                    .unwrap_or_default();
                tags.sort_unstable();

                let comp_str = self
                    .components
                    .get(v)
                    .map(|c| format!(" [composed of: {}]", c.join(" + ")))
                    .unwrap_or_default();

                if tags.is_empty() {
                    out.push_str(&format!("  • {v}{comp_str}\n"));
                } else {
                    out.push_str(&format!("  • {v} <- {{ {} }}{comp_str}\n", tags.join(", ")));
                }
            }
        }

        if !self.named_sets.is_empty() {
            out.push_str("\nSets:\n");
            let mut names: Vec<&String> = self.named_sets.keys().collect();
            names.sort();
            for n in names {
                let members = &self.named_sets[n];
                out.push_str(&format!("  • {n} = {{ {} }}\n", members.join(", ")));
            }
        }

        if !self.orderings.is_empty() {
            out.push_str("\nOrderings:\n");
            for grp in &self.orderings {
                out.push_str(&format!("  • [ {} ]\n", grp.items.join(" < ")));
            }
        }

        if !self.constraints.is_empty() {
            out.push_str("\nConstraints (verified ✓):\n");
            for c in &self.constraints {
                out.push_str(&format!("  ✓ {} = {}\n", c.target, c.expr));
            }
        }

        if !self.compose_rules.is_empty() {
            out.push_str("\nComposition Rules:\n");
            let mut names: Vec<&String> = self.compose_rules.keys().collect();
            names.sort();
            for name in names {
                let (parts, _) = &self.compose_rules[name];
                let rhs: Vec<String> = parts
                    .iter()
                    .map(|p| {
                        if p.distinct {
                            format!("distinct {}", p.label)
                        } else {
                            p.label.clone()
                        }
                    })
                    .collect();
                out.push_str(&format!("  • {name} = {}\n", rhs.join(" + ")));
            }
        }

        let mut act_keys: Vec<(String, usize)> = self.action_cache.keys().cloned().collect();
        act_keys.sort();
        if !act_keys.is_empty() {
            out.push_str("\nInferred Relations:\n");
            let domain = self.domain_entities();
            for (name, arity) in act_keys {
                let trait_badge = self
                    .action_traits
                    .get(&name)
                    .map(|ts| {
                        let mut v: Vec<String> = ts.iter().map(|t| t.to_string()).collect();
                        v.sort();
                        format!(", {}", v.join(", "))
                    })
                    .unwrap_or_default();
                out.push_str(&format!("  {name} (arity {arity}{trait_badge}):\n"));
                let pairs = self.collect_relation_tuples(&name, arity, &domain)?;
                if pairs.is_empty() {
                    out.push_str("    (no matching tuples)\n");
                } else {
                    for p in pairs {
                        out.push_str(&format!("    • {}\n", p.join(" -> ")));
                    }
                }
            }
        }

        Ok(out.trim_end().to_string())
    }

    fn collect_relation_tuples(
        &self,
        name: &str,
        arity: usize,
        domain: &[String],
    ) -> Result<Vec<Vec<String>>, Diagnostic> {
        let mut tuples = Vec::new();
        if domain.len().saturating_pow(arity as u32) <= 5_000 {
            for tup in power_tuples(domain, arity) {
                if self.eval_action(name, &tup)? {
                    tuples.push(tup);
                }
            }
        } else if let Some(cached) = self.action_cache.get(&(name.to_string(), arity)) {
            tuples = cached.iter().cloned().collect();
            tuples.sort();
        }
        Ok(tuples)
    }

    pub fn kb_to_json(&mut self) -> Result<JsonValue, Diagnostic> {
        self.ensure_materialized()?;
        let mut data_list: Vec<String> = self.raw_data.iter().cloned().collect();
        data_list.sort_by_key(|s| self.entities.iter().position(|e| e == s).unwrap_or(0));

        let mut vars_obj = Vec::new();
        for v in &self.variables {
            let mut tags: Vec<String> = self
                .lineage
                .get(v)
                .map(|set| set.iter().filter(|t| *t != v).cloned().collect())
                .unwrap_or_default();
            tags.sort();
            vars_obj.push((
                v.clone(),
                JsonValue::Array(tags.into_iter().map(JsonValue::Str).collect()),
            ));
        }

        let mut sets_obj = Vec::new();
        let mut set_names: Vec<&String> = self.named_sets.keys().collect();
        set_names.sort();
        for n in set_names {
            sets_obj.push((
                n.clone(),
                JsonValue::Array(
                    self.named_sets[n]
                        .iter()
                        .cloned()
                        .map(JsonValue::Str)
                        .collect(),
                ),
            ));
        }

        let orderings_arr: Vec<JsonValue> = self
            .orderings
            .iter()
            .map(|g| JsonValue::Array(g.items.iter().cloned().map(JsonValue::Str).collect()))
            .collect();

        let mut relations_obj = Vec::new();
        let mut act_keys: Vec<(String, usize)> = self.action_cache.keys().cloned().collect();
        act_keys.sort();
        let domain = self.domain_entities();
        for (name, arity) in act_keys {
            let tuples = self.collect_relation_tuples(&name, arity, &domain)?;
            let arr = tuples
                .into_iter()
                .map(|t| JsonValue::Array(t.into_iter().map(JsonValue::Str).collect()))
                .collect();
            relations_obj.push((name, JsonValue::Array(arr)));
        }

        Ok(JsonValue::obj(vec![
            (
                "data",
                JsonValue::Array(data_list.into_iter().map(JsonValue::Str).collect()),
            ),
            ("variables", JsonValue::Object(vars_obj)),
            ("sets", JsonValue::Object(sets_obj)),
            ("orderings", JsonValue::Array(orderings_arr)),
            ("relations", JsonValue::Object(relations_obj)),
        ]))
    }

    pub fn format_mermaid(&mut self) -> Result<String, Diagnostic> {
        self.ensure_materialized()?;
        let mut out = String::from("flowchart LR\n");
        let mut node_ids: HashMap<String, String> = HashMap::new();

        for (idx, ent) in self.entities.iter().enumerate() {
            let id = format!("n{idx}");
            let escaped = ent.replace('"', "\\\"");
            if self.raw_data.contains(ent) {
                out.push_str(&format!("  {id}([\"{escaped}\"])\n"));
            } else {
                out.push_str(&format!("  {id}[\"{escaped}\"]\n"));
            }
            node_ids.insert(ent.clone(), id);
        }

        // Direct `<-` edges
        for ent in &self.entities {
            if let Some(parents) = self.direct_parents.get(ent) {
                for p in parents {
                    if let (Some(u), Some(v)) = (node_ids.get(ent), node_ids.get(p)) {
                        out.push_str(&format!("  {u} -->|\"<-\"| {v}\n"));
                    }
                }
            }
            if let Some(comps) = self.components.get(ent) {
                for c in comps {
                    if let (Some(u), Some(v)) = (node_ids.get(c), node_ids.get(ent)) {
                        out.push_str(&format!("  {u} -.->|\"+\"| {v}\n"));
                    }
                }
            }
        }

        // Ordering chains
        for grp in &self.orderings {
            for pair in grp.items.windows(2) {
                if let (Some(u), Some(v)) = (node_ids.get(&pair[0]), node_ids.get(&pair[1])) {
                    out.push_str(&format!("  {u} -.->|\"<\"| {v}\n"));
                }
            }
        }

        // Binary inferred relations
        let mut act_keys: Vec<(String, usize)> = self.action_cache.keys().cloned().collect();
        act_keys.sort();
        let domain = self.domain_entities();
        for (name, arity) in act_keys {
            if arity == 2 {
                let esc_rel = name.replace('"', "\\\"");
                for tup in self.collect_relation_tuples(&name, 2, &domain)? {
                    if let (Some(u), Some(v)) = (node_ids.get(&tup[0]), node_ids.get(&tup[1])) {
                        out.push_str(&format!("  {u} ==>|\"{esc_rel}\"| {v}\n"));
                    }
                }
            }
        }

        Ok(out.trim_end().to_string())
    }

    pub fn format_dot(&mut self) -> Result<String, Diagnostic> {
        self.ensure_materialized()?;
        let mut out = String::from("digraph ThinkKB {\n  rankdir=LR;\n  node [fontname=\"monospace\"];\n");

        for ent in &self.entities {
            let esc = ent.replace('"', "\\\"");
            let shape = if self.raw_data.contains(ent) {
                "ellipse"
            } else {
                "box"
            };
            out.push_str(&format!("  \"{esc}\" [shape={shape}];\n"));
        }

        for ent in &self.entities {
            let u = ent.replace('"', "\\\"");
            if let Some(parents) = self.direct_parents.get(ent) {
                for p in parents {
                    let v = p.replace('"', "\\\"");
                    out.push_str(&format!("  \"{u}\" -> \"{v}\" [label=\"<-\", style=dashed];\n"));
                }
            }
            if let Some(comps) = self.components.get(ent) {
                for c in comps {
                    let cu = c.replace('"', "\\\"");
                    out.push_str(&format!("  \"{cu}\" -> \"{u}\" [label=\"+\", style=dotted];\n"));
                }
            }
        }

        for grp in &self.orderings {
            for pair in grp.items.windows(2) {
                let u = pair[0].replace('"', "\\\"");
                let v = pair[1].replace('"', "\\\"");
                out.push_str(&format!(
                    "  \"{u}\" -> \"{v}\" [label=\"<\", color=\"gray50\", style=dotted];\n"
                ));
            }
        }

        let mut act_keys: Vec<(String, usize)> = self.action_cache.keys().cloned().collect();
        act_keys.sort();
        let domain = self.domain_entities();
        for (name, arity) in act_keys {
            if arity == 2 {
                let rel = name.replace('"', "\\\"");
                for tup in self.collect_relation_tuples(&name, 2, &domain)? {
                    let u = tup[0].replace('"', "\\\"");
                    let v = tup[1].replace('"', "\\\"");
                    out.push_str(&format!("  \"{u}\" -> \"{v}\" [label=\"{rel}\"];\n"));
                }
            }
        }

        out.push('}');
        Ok(out)
    }

    // ---- Editor / LSP Inspection Helpers ----

    pub fn describe_symbol_markdown(&mut self, sym: &str) -> Option<String> {
        let _ = self.ensure_materialized();
        let mut sections = Vec::new();

        // 1. Named set?
        if let Some(members) = self.named_sets.get(sym) {
            let preview = if members.is_empty() {
                "(empty)".to_string()
            } else {
                format!("`{{ {} }}`", members.join(", "))
            };
            sections.push(format!("**Set** `{sym}` ({} members)\n\n{preview}", members.len()));
        }

        // 2. Composition rule?
        if let Some((parts, _)) = self.compose_rules.get(sym) {
            let rhs: Vec<String> = parts
                .iter()
                .map(|p| {
                    if p.distinct {
                        format!("distinct {}", p.label)
                    } else {
                        p.label.clone()
                    }
                })
                .collect();
            sections.push(format!(
                "**Composition Rule** `{sym} = {}`",
                rhs.join(" + ")
            ));
        }

        // 3. Derived concept?
        if let Some((expr, _)) = self.derived_concepts.get(sym) {
            let matches = self.domain_for(Some(sym));
            sections.push(format!(
                "**Derived Concept** `{sym} = {expr}`\n\nMatching instances ({}): `{}`",
                matches.len(),
                if matches.is_empty() {
                    "none".into()
                } else {
                    matches.join(", ")
                }
            ));
        }

        // 4. Entity / Data / Variable?
        if self.entity_set.contains(sym) {
            let badge = if self.raw_data.contains(sym) {
                "Data"
            } else {
                "Entity"
            };
            let mut details = format!("**{badge}** `{sym}`");
            if let Some(lin) = self.lineage.get(sym) {
                let mut tags: Vec<&str> = lin
                    .iter()
                    .filter(|t| t.as_str() != sym)
                    .map(|s| s.as_str())
                    .collect();
                tags.sort_unstable();
                if !tags.is_empty() {
                    details.push_str(&format!("\n\n- **Lineage**: `{{ {} }}`", tags.join(", ")));
                }
            }
            if let Some(comps) = self.components.get(sym) {
                details.push_str(&format!("\n- **Composed of**: `{}`", comps.join(" + ")));
            }
            for grp in &self.orderings {
                if let Some(r) = self.rank_in_group(sym, grp) {
                    details.push_str(&format!(
                        "\n- **Ordering**: rank {} of {} in `[ {} ]`",
                        r + 1,
                        grp.items.len(),
                        grp.items.join(" < ")
                    ));
                }
            }
            if self.raw_data.contains(sym) || self.direct_parents.values().any(|ps| ps.iter().any(|p| p == sym)) {
                let instances: Vec<String> = self
                    .variables
                    .iter()
                    .filter(|v| v.as_str() != sym && self.entity_matches(v, sym))
                    .cloned()
                    .collect();
                if !instances.is_empty() {
                    details.push_str(&format!(
                        "\n- **Instances ({})**: `{}`",
                        instances.len(),
                        instances.join(", ")
                    ));
                }
            }
            for c in &self.constraints {
                if c.target == sym {
                    details.push_str(&format!("\n- **Constraint**: `{sym} = {}`", c.expr));
                }
            }
            sections.push(details);
        }

        // 5. Action relation?
        let mut arities: Vec<usize> = self
            .action_facts
            .keys()
            .chain(self.action_rules.keys())
            .filter(|(n, _)| n == sym)
            .map(|(_, a)| *a)
            .collect();
        arities.sort_unstable();
        arities.dedup();
        for arity in arities {
            let mut details = format!("**Action** `{sym}` (arity {arity})");
            if let Some(traits) = self.action_traits.get(sym) {
                let mut ts: Vec<String> = traits.iter().map(|t| t.to_string()).collect();
                ts.sort();
                details.push_str(&format!(" — *{}*", ts.join(", ")));
            }
            if let Some(rules) = self.action_rules.get(&(sym.to_string(), arity)) {
                for r in rules {
                    details.push_str(&format!(
                        "\n\n```think\n{sym}: {} = {}\n```",
                        r.params.join(" -> "),
                        r.body
                    ));
                }
            }
            let domain = self.domain_entities();
            if let Ok(tuples) = self.collect_relation_tuples(sym, arity, &domain) {
                if !tuples.is_empty() {
                    let preview: Vec<String> = tuples
                        .iter()
                        .take(8)
                        .map(|t| format!("`{}`", t.join(" -> ")))
                        .collect();
                    let suffix = if tuples.len() > 8 {
                        format!(", … ({} total)", tuples.len())
                    } else {
                        String::new()
                    };
                    details.push_str(&format!("\n\n**Inferred**: {}{}", preview.join(", "), suffix));
                }
            }
            sections.push(details);
        }

        if sections.is_empty() {
            None
        } else {
            Some(sections.join("\n\n---\n\n"))
        }
    }

    pub fn completion_items(&self) -> Vec<(String, DefKind, String)> {
        let mut items = Vec::new();
        let mut seen = HashSet::new();

        for d in &self.raw_data {
            if seen.insert(d.clone()) {
                items.push((d.clone(), DefKind::Data, "raw data".into()));
            }
        }
        for v in &self.variables {
            if seen.insert(v.clone()) {
                items.push((v.clone(), DefKind::Variable, "entity / variable".into()));
            }
        }
        for s in self.named_sets.keys() {
            if seen.insert(s.clone()) {
                items.push((s.clone(), DefKind::Set, "named set".into()));
            }
        }
        for c in self.derived_concepts.keys() {
            if seen.insert(c.clone()) {
                items.push((c.clone(), DefKind::Concept, "derived concept".into()));
            }
        }
        for r in self.compose_rules.keys() {
            if seen.insert(r.clone()) {
                items.push((r.clone(), DefKind::Compose, "composition rule".into()));
            }
        }
        for (a, arity) in self.action_facts.keys().chain(self.action_rules.keys()) {
            if seen.insert(a.clone()) {
                items.push((a.clone(), DefKind::Action, format!("action (arity {arity})")));
            }
        }

        items.sort_by(|a, b| a.0.cmp(&b.0));
        items
    }
}

// ---- Utility Functions ----

fn cartesian_product(slots: &[Vec<String>]) -> Vec<Vec<String>> {
    let mut acc: Vec<Vec<String>> = vec![Vec::new()];
    for slot in slots {
        let mut next = Vec::with_capacity(acc.len() * slot.len());
        for prefix in &acc {
            for item in slot {
                let mut row = prefix.clone();
                row.push(item.clone());
                next.push(row);
            }
        }
        acc = next;
    }
    acc
}

fn power_tuples(domain: &[String], arity: usize) -> Vec<Vec<String>> {
    let slots: Vec<Vec<String>> = (0..arity).map(|_| domain.to_vec()).collect();
    cartesian_product(&slots)
}

fn edit_distance(a: &str, b: &str) -> usize {
    let ac: Vec<char> = a.chars().collect();
    let bc: Vec<char> = b.chars().collect();
    let mut dp: Vec<usize> = (0..=bc.len()).collect();
    for (i, &ca) in ac.iter().enumerate() {
        let mut prev = dp[0];
        dp[0] = i + 1;
        for (j, &cb) in bc.iter().enumerate() {
            let temp = dp[j + 1];
            let cost = usize::from(ca != cb);
            dp[j + 1] = (dp[j] + 1).min(dp[j + 1] + 1).min(prev + cost);
            prev = temp;
        }
    }
    dp[bc.len()]
}

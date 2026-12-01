use crate::ast::*;
use crate::lexer::Diagnostic;
use std::collections::{HashMap, HashSet, VecDeque};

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

    // ---- Materialized / Derived Caches ----
    dirty: bool,
    /// Transitive closure of labels/concepts carried by each entity
    lineage: HashMap<String, HashSet<String>>,
    /// Materialized truth table for action predicates `(name, args) -> true`
    action_cache: HashMap<(String, usize), HashSet<Vec<String>>>,
}

impl Engine {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn execute_program(&mut self, stmts: &[Stmt]) -> Result<Vec<ExecOutput>, Diagnostic> {
        let mut outputs = Vec::new();
        for stmt in stmts {
            if let Some(out) = self.execute_stmt(stmt)? {
                outputs.push(out);
            }
        }
        // Always ensure constraints hold even if there were no trailing queries
        self.ensure_materialized()?;
        Ok(outputs)
    }

    pub fn execute_stmt(&mut self, stmt: &Stmt) -> Result<Option<ExecOutput>, Diagnostic> {
        match stmt {
            Stmt::DataDecl { name, .. } => {
                self.register_entity(name);
                self.raw_data.insert(name.clone());
                self.dirty = true;
                Ok(None)
            }
            Stmt::Fact { name, rhs, .. } => {
                self.apply_fact(name, rhs);
                self.dirty = true;
                Ok(None)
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
                Ok(None)
            }
            Stmt::SetGroup {
                items, shared_rhs, ..
            } => {
                for item in items {
                    self.register_variable(&item.name);
                    if let Some(rhs) = &item.rhs {
                        self.apply_fact(&item.name, rhs);
                    }
                    if let Some(shared) = shared_rhs {
                        self.apply_fact(&item.name, shared);
                    }
                }
                self.dirty = true;
                Ok(None)
            }
            Stmt::NamedSet { name, members, .. } => {
                for m in members {
                    self.register_variable(m);
                }
                self.named_sets.insert(name.clone(), members.clone());
                self.dirty = true;
                Ok(None)
            }
            Stmt::ComposeRule { name, parts, span } => {
                for p in parts {
                    if !self.is_known_symbol(&p.label) {
                        return Err(self.unknown_symbol_error(&p.label, *span));
                    }
                }
                self.register_entity(name);
                self.compose_rules
                    .insert(name.clone(), (parts.clone(), *span));
                self.dirty = true;
                Ok(None)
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
                    self.derived_concepts
                        .insert(name.clone(), (expr.clone(), *span));
                }
                self.dirty = true;
                Ok(None)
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
                self.named_sets.insert(name.clone(), members);
                self.dirty = true;
                Ok(None)
            }
            Stmt::ActionFact { name, arg_sets, .. } => {
                let arity = arg_sets.len();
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
                Ok(None)
            }
            Stmt::ActionRule {
                name,
                params,
                body,
                span,
            } => {
                let mut bound = HashSet::new();
                for p in params {
                    if !bound.insert(p.clone()) {
                        return Err(Diagnostic::new(
                            format!("duplicate parameter `{p}` in action rule `{name}`"),
                            *span,
                        ));
                    }
                }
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
                Ok(None)
            }
            Stmt::Check { expr, .. } => {
                self.ensure_materialized()?;
                let free_vars = self.collect_free_query_vars(expr)?;
                if free_vars.is_empty() {
                    let val = self.eval_closed(expr, &HashMap::new(), None)?;
                    Ok(Some(ExecOutput::CheckBool {
                        expr_str: expr.to_string(),
                        value: val,
                    }))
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
                    Ok(Some(ExecOutput::CheckBindings {
                        expr_str: expr.to_string(),
                        vars: free_vars,
                        rows,
                    }))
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
                    .with_hint("use `find` to search for unknown variables, then `explain` a specific result"));
                }
                let proof = self.explain_expr(expr, &HashMap::new(), None)?;
                Ok(Some(ExecOutput::Explain(proof)))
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
                    let proof = self.explain_expr(expr, &HashMap::new(), None)?;
                    return Err(Diagnostic::new(
                        format!("assertion failed: `{expr}` evaluated to false"),
                        *span,
                    )
                    .with_hint(proof.render().trim().replace('\n', "\n           ")));
                }
                Ok(Some(ExecOutput::AssertPass {
                    expr_str: expr.to_string(),
                }))
            }
            Stmt::Find(query) => {
                self.ensure_materialized()?;
                let rows = self.solve_find(query)?;
                let vars = query.vars.iter().map(|v| v.name.clone()).collect();
                Ok(Some(ExecOutput::FindResults { vars, rows }))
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
                Ok(Some(ExecOutput::PossibleResults {
                    target: target.clone(),
                    combinations,
                }))
            }
        }
    }

    // ---- Registration Helpers ----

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
                    || self.action_rules.contains_key(&key);
                if !exists {
                    // Check if action exists with a different arity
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
                    return Err(Diagnostic::new(
                        format!("unknown action `{name}`"),
                        *span,
                    ));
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
        let mut maybe_push = |sym: &str| {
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
                maybe_push(left);
                maybe_push(right);
            }
            Expr::Distinct { args, .. } | Expr::ActionCall { args, .. } => {
                for a in args {
                    maybe_push(a);
                }
            }
            Expr::Quantifier { var, body, .. } => {
                let inserted = bound.insert(var.clone());
                self.collect_vars_rec(body, bound, free, seen);
                if inserted {
                    bound.remove(var);
                }
            }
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

        // 3. Joint Fixpoint Loop over Lineage, ComposeRules, DerivedConcepts, and ActionRules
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
        let action_keys: Vec<((String, usize), Vec<ActionRuleDef>)> = self
            .action_rules
            .iter()
            .map(|(k, r)| (k.clone(), r.clone()))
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

            // 3d. Action rules stratified fixpoint over active domain
            if !universe.is_empty() && !action_keys.is_empty() {
                let mut next_actions: HashMap<(String, usize), HashSet<Vec<String>>> = HashMap::new();
                for (key, tuples) in &self.action_facts {
                    next_actions.insert(key.clone(), tuples.iter().cloned().collect());
                }
                for ((act_name, arity), rules) in &action_keys {
                    let key = (act_name.clone(), *arity);
                    let set_entry = next_actions.entry(key.clone()).or_default().clone();
                    let mut updated_set = set_entry;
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
                        return Err(Diagnostic::new(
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
                    return Err(Diagnostic::new(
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
            // Verify every `distinct` slot is distinct from all other slots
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
        // Prefer concrete leaf instances (entities that no other entity specializes via `<-`)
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
        self.gen_combos_rec(&domain, parts, 0, &mut current, &mut seen_canonical, &mut results);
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
            // Deduplicate symmetric combinations (`alice + bob` == `bob + alice`)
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

    /// Active variables/instances used for quantification (`find`, `all`, `any`, action tables).
    pub fn domain_entities(&self) -> Vec<String> {
        if !self.variables.is_empty() {
            self.variables.clone()
        } else {
            self.entities.clone()
        }
    }

    fn domain_for(&self, domain_opt: Option<&str>) -> Vec<String> {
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

    /// Does `subject == target` hold?
    /// True iff `subject == target`, `target` is in `lineage(subject)`, or `target` is a named set containing `subject`.
    pub fn entity_matches(&self, subject: &str, target: &str) -> bool {
        if subject == target {
            return true;
        }
        if let Some(members) = self.named_sets.get(target) {
            if members.iter().any(|m| m == subject || self.entity_matches(subject, m)) {
                return true;
            }
        }
        self.lineage
            .get(subject)
            .map_or(false, |lin| lin.contains(target))
    }

    /// Find `entity`'s rank in `group` (direct or closest `<-` ancestor).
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

    /// Compare `left` and `right` using implicit `[ ... ]` ordering groups.
    /// Returns `Some((result, group_idx, rank_left, rank_right))` if comparable, `None` otherwise.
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
        let key = (name.to_string(), args.len());
        if let Some(cache) = self.action_cache.get(&key) {
            if cache.contains(args) {
                return Ok(true);
            }
        }
        // Also support direct evaluation when arguments include raw data symbols (e.g. `? pays: company -> employee`)
        // or high-arity non-materialized rules!
        let mut active_stack = HashSet::new();
        self.eval_action_on_demand(name, args, &mut active_stack)
    }

    fn eval_action_on_demand(
        &self,
        name: &str,
        args: &[String],
        active_stack: &mut HashSet<(String, Vec<String>)>,
    ) -> Result<bool, Diagnostic> {
        let key = (name.to_string(), args.len());
        if let Some(cache) = self.action_cache.get(&key) {
            if cache.contains(args) {
                return Ok(true);
            }
        }
        // If `key` was materialized during `ensure_materialized` and all args are active domain variables,
        // `action_cache` already contains the exact fixpoint truth table!
        if !self.dirty {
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

        // While materializing bottom-up (`self.dirty == true`), consult `action_cache` from prior fixpoint
        // iterations rather than recursing top-down into rules being computed!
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
        // Check if expr has any unbound existential variables (like `Z` in `parent_of(A, Z) and ancestor(Z, B)`)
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
            Expr::Ident(_, _) | Expr::SubjectOrder { .. } => {}
            Expr::Not(..) => {
                // Existentials inside `not (...)` are scoped to the negated subexpression!
            }
            Expr::Binary { op, left, right, .. } => match op {
                LogicOp::And => {
                    self.collect_existentials(left, env, out, seen);
                    self.collect_existentials(right, env, out, seen);
                }
                _ => {
                    // For `or` / `xor` / `=>`, each branch evaluates its own existentials independently!
                }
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
                }
            }
        }
    }

    // ---- 3-Valued Kleene Partial Evaluator for Early Pruning in CSP / `find` ----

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
                            // Early pruning! Even if later args are unbound, a collision already occurred!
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
                    let key = (name.clone(), resolved.len());
                    if !self.dirty {
                        self.eval_action(name, &resolved).ok()
                    } else {
                        // During bottom-up fixpoint, `action_cache` has current iteration truths
                        Some(
                            self.action_cache
                                .get(&key)
                                .map_or(false, |s| s.contains(&resolved)),
                        )
                    }
                } else {
                    None
                }
            }
            Expr::Quantifier { .. } => None,
        }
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

    fn explain_expr(
        &self,
        expr: &Expr,
        env: &HashMap<String, String>,
        subject: Option<&str>,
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
                let child = self.explain_expr(inner, env, subject)?;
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
                let lp = self.explain_expr(left, env, subject)?;
                let rp = self.explain_expr(right, env, subject)?;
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
                // Check if direct ground fact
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

                let mut children = Vec::new();
                if let Some(rules) = self.action_rules.get(&key) {
                    for rule in rules {
                        let mut rule_env = HashMap::new();
                        for (p, v) in rule.params.iter().zip(resolved.iter()) {
                            rule_env.insert(p.clone(), v.clone());
                        }
                        // Only expand non-self-recursive subproofs cleanly
                        let mut existentials = Vec::new();
                        let mut seen = HashSet::new();
                        self.collect_existentials(&rule.body, &rule_env, &mut existentials, &mut seen);
                        if existentials.is_empty() && !expr_calls_action(&rule.body, name) {
                            children.push(self.explain_expr(&rule.body, &rule_env, None)?);
                        }
                    }
                }

                Ok(Proof {
                    summary,
                    result: res,
                    children,
                })
            }
            Expr::Quantifier { .. } => {
                let res = self.eval_closed(expr, env, subject)?;
                Ok(Proof {
                    summary: self.substitute_expr_str(expr, env),
                    result: res,
                    children: Vec::new(),
                })
            }
        }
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
                return format!("`{left}` not in set `{right}` = {{ {} }}", members.join(", "));
            }
        }
        if matched {
            if let Some(chain) = self.find_lineage_path(left, right) {
                format!("via {}", chain.join(" <- "))
            } else if let Some(comps) = self.components.get(left) {
                // Check if `left` matched a composition rule that leads to `right`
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
                let kw = match kind {
                    QuantKind::All => "all",
                    QuantKind::Any => "any",
                };
                if let Some(d) = domain {
                    format!("{kw} {var} in {d}: {}", self.substitute_expr_str(body, env))
                } else {
                    format!("{kw} {var}: {}", self.substitute_expr_str(body, env))
                }
            }
        }
    }

    // ---- Knowledge Base Summary / Inspector ----

    pub fn format_summary(&mut self) -> Result<String, Diagnostic> {
        self.ensure_materialized()?;
        let mut out = String::new();

        // 1. Data symbols
        let mut data_list: Vec<&str> = self.raw_data.iter().map(|s| s.as_str()).collect();
        data_list.sort_by_key(|s| self.entities.iter().position(|e| e == s).unwrap_or(0));
        if !data_list.is_empty() {
            out.push_str(&format!("Data: {}\n", data_list.join(", ")));
        }

        // 2. Variables & Lineage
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

        // 3. Named sets
        if !self.named_sets.is_empty() {
            out.push_str("\nSets:\n");
            let mut names: Vec<&String> = self.named_sets.keys().collect();
            names.sort();
            for n in names {
                let members = &self.named_sets[n];
                out.push_str(&format!("  • {n} = {{ {} }}\n", members.join(", ")));
            }
        }

        // 4. Implicit Orderings
        if !self.orderings.is_empty() {
            out.push_str("\nOrderings:\n");
            for grp in &self.orderings {
                out.push_str(&format!("  • [ {} ]\n", grp.items.join(" < ")));
            }
        }

        // 5. Verified Constraints
        if !self.constraints.is_empty() {
            out.push_str("\nConstraints (verified ✓):\n");
            for c in &self.constraints {
                out.push_str(&format!("  ✓ {} = {}\n", c.target, c.expr));
            }
        }

        // 6. Composition Rules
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

        // 7. Inferred Action Relations
        let mut act_keys: Vec<(String, usize)> = self.action_cache.keys().cloned().collect();
        act_keys.sort();
        if !act_keys.is_empty() {
            out.push_str("\nInferred Relations:\n");
            let domain = self.domain_entities();
            for (name, arity) in act_keys {
                out.push_str(&format!("  {name} (arity {arity}):\n"));
                let mut pairs = Vec::new();
                if domain.len().saturating_pow(arity as u32) <= 5_000 {
                    for tup in power_tuples(&domain, arity) {
                        if self.eval_action(&name, &tup)? {
                            pairs.push(tup.join(" -> "));
                        }
                    }
                } else if let Some(cached) = self.action_cache.get(&(name.clone(), arity)) {
                    for tup in cached {
                        pairs.push(tup.join(" -> "));
                    }
                    pairs.sort();
                }

                if pairs.is_empty() {
                    out.push_str("    (no matching tuples)\n");
                } else {
                    for p in pairs {
                        out.push_str(&format!("    • {p}\n"));
                    }
                }
            }
        }

        Ok(out.trim_end().to_string())
    }
}

// ---- Utility Functions ----

fn expr_calls_action(expr: &Expr, target_action: &str) -> bool {
    match expr {
        Expr::ActionCall { name, .. } => name == target_action,
        Expr::Not(inner, _) => expr_calls_action(inner, target_action),
        Expr::Binary { left, right, .. } => {
            expr_calls_action(left, target_action) || expr_calls_action(right, target_action)
        }
        Expr::Quantifier { body, .. } => expr_calls_action(body, target_action),
        _ => false,
    }
}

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

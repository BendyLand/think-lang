use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Span {
    pub line: usize,
    pub col: usize,
}

impl Span {
    pub fn new(line: usize, col: usize) -> Self {
        Self { line, col }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FactRhs {
    /// `parent <- person`
    Single(String),
    /// `timmy <- alice + bob`
    Composite(Vec<String>),
    /// `alice <- { employee, contractor }`
    Labels(Vec<String>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GroupItem {
    pub name: String,
    pub rhs: Option<FactRhs>,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ComposePart {
    pub label: String,
    pub distinct: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VarSpec {
    pub name: String,
    pub domain: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FindQuery {
    pub vars: Vec<VarSpec>,
    pub condition: Option<Expr>,
    pub span: Span,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RelTrait {
    Symmetric,
    Transitive,
}

impl fmt::Display for RelTrait {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            RelTrait::Symmetric => write!(f, "symmetric"),
            RelTrait::Transitive => write!(f, "transitive"),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SetOp {
    Union,
    Intersect,
    Diff,
}

impl fmt::Display for SetOp {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SetOp::Union => write!(f, "|"),
            SetOp::Intersect => write!(f, "&"),
            SetOp::Diff => write!(f, "\\"),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SetExpr {
    /// Explicit set literal: `{ alice, bob, carol }`
    Literal(Vec<String>, Span),
    /// Named set, label, or concept domain reference: `staff`, `leadership`
    Ref(String, Span),
    /// Binary set algebra operation: `A | B`, `A & B`, `A \ B`
    Binary {
        op: SetOp,
        left: Box<SetExpr>,
        right: Box<SetExpr>,
        span: Span,
    },
}

impl fmt::Display for SetExpr {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SetExpr::Literal(items, _) => write!(f, "{{ {} }}", items.join(", ")),
            SetExpr::Ref(name, _) => write!(f, "{name}"),
            SetExpr::Binary {
                op, left, right, ..
            } => write!(f, "({left} {op} {right})"),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RetractTarget {
    /// `without alice <- associate` or `without alice <- { eng, public }`
    Fact { name: String, rhs: FactRhs },
    /// `without parent_of: alice -> emma`
    ActionFact {
        name: String,
        arg_sets: Vec<Vec<String>>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SolveQuery {
    pub action: String,
    pub domain: String,
    pub codomain: String,
    pub distinct_target: bool,
    pub condition: Option<Expr>,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Stmt {
    /// Import another `.th` file: `use "policy.th"`
    Use {
        path: String,
        span: Span,
    },
    /// Bare atom creation: `employer`
    DataDecl {
        name: String,
        span: Span,
    },
    /// Fact assignment: `parent <- person` or `timmy <- alice + bob`
    Fact {
        name: String,
        rhs: FactRhs,
        span: Span,
    },
    /// Fact retraction (typically inside `given { ... }`): `without alice <- associate`
    Without {
        target: RetractTarget,
        span: Span,
    },
    /// Ordered collection `[ a <- x, b <- x ]` or `[ a, b ] <- x` or `[ a, b, c ]`
    OrderedGroup {
        items: Vec<GroupItem>,
        shared_rhs: Option<FactRhs>,
        span: Span,
    },
    /// Unordered group `{ a, b } <- x` or `{ a <- x, b <- y }`
    SetGroup {
        items: Vec<GroupItem>,
        shared_rhs: Option<FactRhs>,
        span: Span,
    },
    /// Named set collection or set algebra expression:
    /// `staff = { alice, bob, carol }` or `eligible = (staff | contractors) \ leadership`
    NamedSet {
        name: String,
        expr: SetExpr,
        span: Span,
    },
    /// Composition rule: `child = parent + distinct parent`
    ComposeRule {
        name: String,
        parts: Vec<ComposePart>,
        span: Span,
    },
    /// Concept / constraint rule: `employee = not employer` or `leadership = manager or upper-manager`
    ConceptRule {
        name: String,
        expr: Expr,
        span: Span,
    },
    /// Query result bound to a named set: `promotable = find X where can_promote: manager -> X`
    QueryAssign {
        name: String,
        query: FindQuery,
        span: Span,
    },
    /// Ground relational fact: `parent_of: alice -> charlie` or `likes: alice -> { bob, carol }`
    ActionFact {
        name: String,
        arg_sets: Vec<Vec<String>>,
        span: Span,
    },
    /// Parameterized relational rule: `manages: A -> B = ...`
    ActionRule {
        name: String,
        params: Vec<String>,
        body: Expr,
        span: Span,
    },
    /// Relational algebraic trait declaration: `symmetric friends`, `transitive reaches`
    TraitDecl {
        kind: RelTrait,
        targets: Vec<String>,
        span: Span,
    },
    /// Scoped hypothetical ("what-if") reasoning block: `given { ... }`
    Given {
        body: Vec<Stmt>,
        span: Span,
    },
    /// Relational constraint solver: `solve assigned: shift -> engineer where ...`
    Solve(SolveQuery),
    /// Truth / binding check: `? pays: company -> associate` or `check ...`
    Check {
        expr: Expr,
        span: Span,
    },
    /// Step-by-step reasoning explanation: `explain can_promote: manager -> associate`
    Explain {
        expr: Expr,
        span: Span,
    },
    /// Self-checking script assertion: `assert company > associate`
    Assert {
        expr: Expr,
        span: Span,
    },
    /// Declarative LINQ/SQL-style query: `find A, B in staff where manages: A -> B`
    Find(FindQuery),
    /// Enumerate valid combinations matching a composition rule: `possible child`
    Possible {
        target: String,
        span: Span,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CmpOp {
    Eq,
    NotEq,
    In,
    NotIn,
    Lt,
    Gt,
    LtEq,
    GtEq,
}

impl fmt::Display for CmpOp {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let s = match self {
            CmpOp::Eq => "==",
            CmpOp::NotEq => "!=",
            CmpOp::In => "in",
            CmpOp::NotIn => "not in",
            CmpOp::Lt => "<",
            CmpOp::Gt => ">",
            CmpOp::LtEq => "<=",
            CmpOp::GtEq => ">=",
        };
        write!(f, "{s}")
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LogicOp {
    And,
    Or,
    Xor,
    Implies,
}

impl fmt::Display for LogicOp {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let s = match self {
            LogicOp::And => "and",
            LogicOp::Or => "or",
            LogicOp::Xor => "xor",
            LogicOp::Implies => "=>",
        };
        write!(f, "{s}")
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QuantKind {
    All,
    Any,
    No,
    One,
}

impl fmt::Display for QuantKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            QuantKind::All => write!(f, "all"),
            QuantKind::Any => write!(f, "any"),
            QuantKind::No => write!(f, "no"),
            QuantKind::One => write!(f, "one"),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Expr {
    /// Identifier (used in implicit-subject expressions like `not employer`)
    Ident(String, Span),
    /// Prefix negation: `not <expr>`
    Not(Box<Expr>, Span),
    /// Binary boolean connective: `and`, `or`, `xor`, `=>`
    Binary {
        op: LogicOp,
        left: Box<Expr>,
        right: Box<Expr>,
        span: Span,
    },
    /// Comparison between two symbolic terms: `A == company`, `A > B`, `X in staff`
    Compare {
        op: CmpOp,
        left: String,
        right: String,
        span: Span,
    },
    /// Implicit-subject ordering shorthand, e.g. `senior = > associate`
    SubjectOrder {
        op: CmpOp,
        right: String,
        span: Span,
    },
    /// Pairwise distinctness predicate: `distinct(A, B, C)`
    Distinct {
        args: Vec<String>,
        span: Span,
    },
    /// Action invocation: `manages(A, B)` or `manages: A -> B`
    ActionCall {
        name: String,
        args: Vec<String>,
        span: Span,
    },
    /// Bounded quantifier: `all X in staff: ...`, `any X: ...`, `no X in docs: ...`, `one X in role: ...`
    Quantifier {
        kind: QuantKind,
        var: String,
        domain: Option<String>,
        body: Box<Expr>,
        span: Span,
    },
    /// Hypothetical contradiction check: `contradicts { intern <- employer }`
    Contradicts {
        stmts: Vec<Stmt>,
        span: Span,
    },
}

impl Expr {
    pub fn span(&self) -> Span {
        match self {
            Expr::Ident(_, s)
            | Expr::Not(_, s)
            | Expr::Binary { span: s, .. }
            | Expr::Compare { span: s, .. }
            | Expr::SubjectOrder { span: s, .. }
            | Expr::Distinct { span: s, .. }
            | Expr::ActionCall { span: s, .. }
            | Expr::Quantifier { span: s, .. }
            | Expr::Contradicts { span: s, .. } => *s,
        }
    }
}

impl fmt::Display for Expr {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Expr::Ident(name, _) => write!(f, "{name}"),
            Expr::Not(inner, _) => match inner.as_ref() {
                Expr::Ident(_, _) | Expr::Distinct { .. } | Expr::Contradicts { .. } => {
                    write!(f, "not {inner}")
                }
                _ => write!(f, "not ({inner})"),
            },
            Expr::Binary {
                op, left, right, ..
            } => write!(f, "({left} {op} {right})"),
            Expr::Compare {
                op, left, right, ..
            } => write!(f, "{left} {op} {right}"),
            Expr::SubjectOrder { op, right, .. } => write!(f, "{op} {right}"),
            Expr::Distinct { args, .. } => write!(f, "distinct({})", args.join(", ")),
            Expr::ActionCall { name, args, .. } => {
                write!(f, "{name}: {}", args.join(" -> "))
            }
            Expr::Quantifier {
                kind,
                var,
                domain,
                body,
                ..
            } => {
                if let Some(d) = domain {
                    write!(f, "{kind} {var} in {d}: {body}")
                } else {
                    write!(f, "{kind} {var}: {body}")
                }
            }
            Expr::Contradicts { stmts, .. } => {
                write!(
                    f,
                    "contradicts {{ {} statement{} }}",
                    stmts.len(),
                    if stmts.len() == 1 { "" } else { "s" }
                )
            }
        }
    }
}

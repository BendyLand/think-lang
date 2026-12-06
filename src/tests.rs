use crate::engine::{Engine, ExecOutput};
use crate::json::{parse_json, JsonValue};
use crate::lsp::analyze_source;
use crate::parser::parse_str;
use std::path::Path;

fn run_script(src: &str) -> Result<(Engine, Vec<ExecOutput>), String> {
    let stmts = parse_str(src).map_err(|d| d.render("<test>", src))?;
    let mut engine = Engine::new();
    let outputs = engine
        .execute_program(&stmts)
        .map_err(|d| d.render("<test>", src))?;
    Ok((engine, outputs))
}

fn run_script_at(src: &str, path: &Path) -> Result<(Engine, Vec<ExecOutput>), String> {
    let name = path.to_string_lossy();
    let stmts = parse_str(src).map_err(|d| d.render(&name, src))?;
    let mut engine = Engine::new();
    engine.set_current_file(path);
    let outputs = engine
        .execute_program(&stmts)
        .map_err(|d| d.render(&name, src))?;
    Ok((engine, outputs))
}

#[test]
fn readme_example_1_composition_and_distinct() {
    let src = r#"
person
parent <- person
child  <- person
child = parent + distinct parent

alice <- parent
bob   <- parent
outsider <- person

kid   <- alice + bob
clone <- alice + alice
pair  <- alice + outsider

? kid == child
? kid == person
? clone == child
? pair == child
possible child
"#;
    let (_, outs) = run_script(src).expect("should succeed");
    assert!(matches!(outs[0], ExecOutput::CheckBool { value: true, .. }));
    assert!(matches!(outs[1], ExecOutput::CheckBool { value: true, .. }));
    assert!(matches!(outs[2], ExecOutput::CheckBool { value: false, .. }));
    assert!(matches!(outs[3], ExecOutput::CheckBool { value: false, .. }));
    match &outs[4] {
        ExecOutput::PossibleResults { combinations, .. } => {
            assert_eq!(
                combinations,
                &vec![vec!["alice".to_string(), "bob".to_string()]]
            );
        }
        other => panic!("unexpected output: {other:?}"),
    }
}

#[test]
fn readme_example_2_and_original_test_file() {
    let test_th = std::fs::read_to_string("think-files/test.th").expect("read test.th");
    let (mut engine, outs) = run_script(&test_th).expect("test.th should execute cleanly");
    assert!(outs.is_empty());

    let summary = engine.format_summary().expect("summary");
    assert!(summary.contains("company -> associate"));
    assert!(summary.contains("manager -> associate"));

    let queries = parse_str(
        r#"
? pays: company -> associate
? pays: company -> company
? can_promote: manager -> associate
? can_promote: company -> upper-manager
"#,
    )
    .unwrap();
    let q_outs = engine.execute_program(&queries).unwrap();
    assert!(matches!(q_outs[0], ExecOutput::CheckBool { value: true, .. }));
    assert!(matches!(q_outs[1], ExecOutput::CheckBool { value: false, .. }));
    assert!(matches!(q_outs[2], ExecOutput::CheckBool { value: true, .. }));
    assert!(matches!(q_outs[3], ExecOutput::CheckBool { value: false, .. }));
}

#[test]
fn detects_contradiction_on_variable_constraints() {
    let src = r#"
employer
employee
employee = not employer

intern <- employee
intern <- employer
"#;
    let err = run_script(src).err().expect("should catch contradiction");
    assert!(err.contains("logical contradiction"), "got: {err}");
    assert!(err.contains("intern"), "got: {err}");
}

#[test]
fn detects_contradiction_on_invalid_explicit_composite() {
    let src = r#"
person
parent <- person
child <- person
child = parent + distinct parent

alice <- parent
bad_clone <- child
bad_clone <- alice + alice
"#;
    let err = run_script(src).err().expect("should catch distinct violation");
    assert!(err.contains("violates composition rule"), "got: {err}");
}

#[test]
fn handles_left_recursion_cycles_and_stratified_negation() {
    let src = r#"
{ a, b, c, d } <- node
edge: a -> b
edge: b -> a
edge: b -> c

reaches: A -> B = edge(A, B) or (reaches(A, Z) and edge(Z, B))
unreachable: A -> B = not reaches(A, B)

? reaches: a -> c
? reaches: a -> a
? reaches: c -> a
? unreachable: a -> d
? unreachable: a -> c
"#;
    let (_, outs) = run_script(src).expect("fixpoint should terminate cleanly");
    assert!(matches!(outs[0], ExecOutput::CheckBool { value: true, .. }));
    assert!(matches!(outs[1], ExecOutput::CheckBool { value: true, .. }));
    assert!(matches!(outs[2], ExecOutput::CheckBool { value: false, .. }));
    assert!(matches!(outs[3], ExecOutput::CheckBool { value: true, .. }));
    assert!(matches!(outs[4], ExecOutput::CheckBool { value: false, .. }));
}

#[test]
fn multi_level_implicit_ordering_refinement() {
    let src = r#"
employee
[ associate <- employee, manager <- employee ]
[ junior-associate <- associate, senior-associate <- associate ]

dan <- junior-associate
bob <- senior-associate
carol <- manager

assert bob > dan
assert carol > bob
assert carol > dan
assert not (dan > bob)
"#;
    let (_, outs) = run_script(src).expect("ordering assertions should pass");
    assert_eq!(outs.len(), 4);
}

#[test]
fn typo_diagnostics_suggest_closest_symbol() {
    let src = r#"
employer
employee
[ associate <- employee, upper-manager <- employee ]

manages: A -> B = A == upper-manger and B == associate
"#;
    let err = run_script(src).err().expect("should report unknown symbol");
    assert!(
        err.contains("unknown data or variable `upper-manger`"),
        "got: {err}"
    );
    assert!(
        err.contains("did you mean `upper-manager`?"),
        "got: {err}"
    );
}

#[test]
fn shebang_and_open_check_bindings_and_query_assign() {
    let src = r#"#!/usr/bin/env think
role
[ bronze, silver, gold ] <- role

beats: A -> B = A > B

? beats: silver -> Who

winners = find X in role where X > bronze
assert silver in winners and gold in winners and bronze not in winners
"#;
    let (_, outs) = run_script(src).expect("should succeed");
    match &outs[0] {
        ExecOutput::CheckBindings { vars, rows, .. } => {
            assert_eq!(vars, &vec!["Who".to_string()]);
            assert_eq!(rows, &vec![vec!["bronze".to_string()]]);
        }
        other => panic!("expected CheckBindings, got {other:?}"),
    }
}

#[test]
fn hypothetical_given_without_and_contradicts() {
    let src = r#"
employer
employee
[ associate <- employee, manager <- employee, company <- employer ]
employee = not employer

alice <- associate
bob   <- associate
acme  <- company

manages: A -> B = A == manager and B == associate

# Scoped hypothetical with `without` retraction and rollback
given {
    without alice <- associate
    alice <- manager
    assert manages: alice -> bob
    assert not (manages: alice -> alice)
}

# Header-style `given` shorthand
given bob <- manager {
    assert manages: bob -> alice
}

# Base world remains completely unmutated
assert alice == associate and not (manages: alice -> bob)

# First-class `contradicts` expression & solver integration
assert contradicts { alice <- employer }
assert not contradicts { alice <- manager }

safe_for_employer = find X where not contradicts { X <- employer }
assert acme in safe_for_employer and alice not in safe_for_employer
"#;
    let (_, outs) = run_script(src).expect("hypothetical script should succeed");
    assert!(matches!(outs[0], ExecOutput::GivenResults { .. }));
    assert!(matches!(outs[1], ExecOutput::GivenResults { .. }));

    // Ensure genuine errors (e.g. typo in `without`) inside `contradicts { ... }` still surface as errors rather than false positives!
    let bad = r#"
employee
alice <- employee
? contradicts { without alcie <- employee }
"#;
    let err = run_script(bad)
        .err()
        .expect("typo inside contradicts must error");
    assert!(err.contains("unknown data or variable"), "got: {err}");
}

#[test]
fn set_algebra_quantifiers_and_relational_traits() {
    let src = r#"
role
[ intern, eng, lead ] <- role

alice <- intern
bob   <- eng
carol <- lead
contractor_dan

staff = { alice, bob, carol }
all_workers = staff | { contractor_dan }
seniors = lead
non_seniors = (all_workers & role) \ seniors

assert alice in non_seniors and bob in non_seniors
assert carol not in non_seniors and contractor_dan not in non_seniors

# `no` (`none`) and `one` quantifiers
assert one X in staff: X == lead
assert no X in non_seniors: X > eng
assert not (one X in non_seniors: X in role)

# `symmetric` & `transitive` traits
symmetric peer
transitive chain

peer: alice -> bob
chain: alice -> bob
chain: bob -> carol

assert peer: bob -> alice
assert chain: alice -> carol
assert not (chain: carol -> alice)

explain peer: bob -> alice
explain chain: alice -> carol
explain any X in staff: X == lead
"#;
    let (_, outs) = run_script(src).expect("set algebra, quantifiers & traits should pass");
    // Verify `explain` proof summaries include symmetric, transitive, and quantifier witness details
    let exp_sym = outs[outs.len() - 3].format_human();
    let exp_trans = outs[outs.len() - 2].format_human();
    let exp_wit = outs[outs.len() - 1].format_human();
    assert!(exp_sym.contains("symmetric"), "got: {exp_sym}");
    assert!(exp_trans.contains("transitive"), "got: {exp_trans}");
    assert!(exp_wit.contains("witness X = carol"), "got: {exp_wit}");
}

#[test]
fn solve_synthesizes_relations_and_detects_unsat() {
    let src = r#"
node
color
{ n1, n2, n3 } <- node
{ red, blue } <- color

symmetric edge
edge: n1 -> n2
edge: n2 -> n3

# Path of 3 nodes is 2-colorable
solve paint: node -> color where
    all A in node: all B in node:
        edge(A, B) => no C in color: (paint(A, C) and paint(B, C))

assert any C in color: (paint(n1, C) and paint(n3, C))

# Adding edge n1 -> n3 creates a triangle (K3), making 2-coloring unsatisfiable
edge: n1 -> n3
solve paint_triangle: node -> color where
    all A in node: all B in node:
        edge(A, B) => no C in color: (paint_triangle(A, C) and paint_triangle(B, C))
"#;
    let (_, outs) = run_script(src).expect("solve script should run");
    assert!(matches!(
        &outs[0],
        ExecOutput::SolveResults {
            pairs: Some(pairs),
            ..
        } if pairs.len() == 3
    ));
    assert!(matches!(
        &outs[2],
        ExecOutput::SolveResults { pairs: None, .. }
    ));
}

#[test]
fn use_imports_and_cycle_detection() {
    let tmp_dir = std::env::temp_dir().join("think_import_test");
    let _ = std::fs::create_dir_all(&tmp_dir);
    let a_path = tmp_dir.join("a.th");
    let b_path = tmp_dir.join("b.th");

    std::fs::write(&a_path, "use \"b.th\"\nperson\n").unwrap();
    std::fs::write(&b_path, "use \"a.th\"\n").unwrap();

    let a_src = std::fs::read_to_string(&a_path).unwrap();
    let err = run_script_at(&a_src, &a_path)
        .err()
        .expect("circular import should fail cleanly");
    assert!(err.contains("circular `use` import"), "got: {err}");

    let _ = std::fs::remove_dir_all(&tmp_dir);
}

#[test]
fn json_and_graph_exporters_and_lsp_analysis() {
    let src = r#"
role
[ associate, manager ] <- role
alice <- associate
carol <- manager
manages: A -> B = A > B
? manages: carol -> alice
"#;
    let (mut engine, outs) = run_script(src).expect("run");

    // JSON round-trip
    let kb_json = engine.kb_to_json().expect("kb json");
    let out_json = outs[0].to_json();
    let payload = JsonValue::obj(vec![("kb", kb_json), ("out", out_json)]);
    let serialized = payload.to_string_pretty();
    let reparsed = parse_json(&serialized).expect("valid JSON");
    assert_eq!(
        reparsed
            .get("out")
            .and_then(|o| o.get("value")),
        Some(&JsonValue::Bool(true))
    );

    // Graph exporters
    let mermaid = engine.format_mermaid().expect("mermaid");
    assert!(mermaid.starts_with("flowchart LR"));
    assert!(mermaid.contains("manages"));

    let dot = engine.format_dot().expect("dot");
    assert!(dot.starts_with("digraph ThinkKB"));
    assert!(dot.contains("->"));

    // LSP hover & live contradiction recovery
    let hover = engine
        .describe_symbol_markdown("alice")
        .expect("hover for alice");
    assert!(hover.contains("associate"));

    let broken_src = "role\nemployee\nemployee = not role\nbob <- role\nbob <- employee\n";
    let (_, diags) = analyze_source(broken_src, None);
    assert_eq!(diags.len(), 1);
    assert!(diags[0].is_contradiction);

    // Mid-typing incomplete line recovery preserves earlier symbols for completions!
    let mid_edit_src = "person\nalice <- person\nmanages: A -> ";
    let (partial_eng, edit_diags) = analyze_source(mid_edit_src, None);
    assert!(!edit_diags.is_empty());
    let completions = partial_eng.completion_items();
    assert!(completions.iter().any(|(name, _, _)| name == "alice"));
}

#[test]
fn all_example_scripts_run_cleanly() {
    let mut paths: Vec<_> = std::fs::read_dir("examples")
        .expect("read examples/")
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().and_then(|s| s.to_str()) == Some("th"))
        .collect();
    paths.sort();

    for path in paths {
        let src = std::fs::read_to_string(&path).unwrap();
        let (_, outs) = run_script_at(&src, &path)
            .unwrap_or_else(|e| panic!("example {} failed:\n{e}", path.display()));
        assert!(
            !outs.is_empty(),
            "example {} produced no query output",
            path.display()
        );
    }
}

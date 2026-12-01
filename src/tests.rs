use crate::engine::{Engine, ExecOutput};
use crate::parser::parse_str;

fn run_script(src: &str) -> Result<(Engine, Vec<ExecOutput>), String> {
    let stmts = parse_str(src).map_err(|d| d.render("<test>", src))?;
    let mut engine = Engine::new();
    let outputs = engine
        .execute_program(&stmts)
        .map_err(|d| d.render("<test>", src))?;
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
            assert_eq!(combinations, &vec![vec!["alice".to_string(), "bob".to_string()]]);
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

    // Verify queries against the loaded test.th Knowledge Base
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
# Cyclic directed graph: a -> b -> a, and b -> c, plus isolated d
{ a, b, c, d } <- node
edge: a -> b
edge: b -> a
edge: b -> c

# Left-recursive transitive closure (classic Prolog infinite-loop trap!)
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
    assert!(err.contains("unknown data or variable `upper-manger`"), "got: {err}");
    assert!(err.contains("did you mean `upper-manager`?"), "got: {err}");
}

#[test]
fn shebang_and_open_check_bindings_and_query_assign() {
    let src = r#"#!/usr/bin/env think
role
[ bronze, silver, gold ] <- role

beats: A -> B = A > B

# Open `?` query with unbound uppercase variable `Who`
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
fn all_example_scripts_run_cleanly() {
    for entry in std::fs::read_dir("examples").expect("read examples/") {
        let path = entry.unwrap().path();
        if path.extension().and_then(|s| s.to_str()) == Some("th") {
            let src = std::fs::read_to_string(&path).unwrap();
            let (_, outs) = run_script(&src)
                .unwrap_or_else(|e| panic!("example {} failed:\n{e}", path.display()));
            assert!(
                !outs.is_empty(),
                "example {} produced no query output",
                path.display()
            );
        }
    }
}


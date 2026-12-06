use crate::engine::Engine;
use crate::parser::parse_str;
use std::fs;
use std::io::{self, BufRead, Write};

const REPL_HELP: &str = "\
Think Interactive Shell — Quick Reference
─────────────────────────────────────────
  Declarations, Imports & Sets:
    use \"policy.th\"                   Import another Think script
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
    given { alice <- manager; ? ... } Run \"what-if\" scenario in an isolated fork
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
";

pub fn run_repl(mut engine: Engine) -> io::Result<()> {
    println!("Think v0.2.0 — Symbolic Logic Language");
    println!("Type `:help` for syntax & commands, `:kb` to inspect state, `:quit` to exit.\n");

    let stdin = io::stdin();
    let mut lines = stdin.lock().lines();
    let mut buffer = String::new();

    loop {
        let prompt = if buffer.is_empty() {
            "think> "
        } else {
            "  ...> "
        };
        print!("{prompt}");
        io::stdout().flush()?;

        let Some(line_res) = lines.next() else {
            println!();
            break;
        };
        let line = line_res?;
        let trimmed = line.trim();

        if buffer.is_empty() {
            if trimmed.is_empty() || trimmed.starts_with('#') {
                continue;
            }
            if matches!(trimmed, ":q" | ":quit" | "quit" | "exit") {
                break;
            }
            if matches!(trimmed, ":h" | ":help" | "help") {
                println!("{REPL_HELP}");
                continue;
            }
            if matches!(trimmed, ":kb" | ":inspect") {
                match engine.format_summary() {
                    Ok(s) if s.is_empty() => println!("(knowledge base is empty)"),
                    Ok(s) => println!("{s}"),
                    Err(d) => eprint!("{}", d.render("<repl>", "")),
                }
                continue;
            }
            if trimmed == ":json" {
                match engine.kb_to_json() {
                    Ok(val) => println!("{}", val.to_string_pretty()),
                    Err(d) => eprint!("{}", d.render("<repl>", "")),
                }
                continue;
            }
            if matches!(trimmed, ":graph" | ":mermaid") {
                match engine.format_mermaid() {
                    Ok(s) => println!("{s}"),
                    Err(d) => eprint!("{}", d.render("<repl>", "")),
                }
                continue;
            }
            if trimmed == ":dot" {
                match engine.format_dot() {
                    Ok(s) => println!("{s}"),
                    Err(d) => eprint!("{}", d.render("<repl>", "")),
                }
                continue;
            }
            if trimmed == ":reset" {
                engine = Engine::new();
                println!("Knowledge base cleared.");
                continue;
            }
            if let Some(rest) = trimmed.strip_prefix(":load") {
                let path = rest.trim();
                if path.is_empty() {
                    eprintln!("usage: :load <path/to/file.th>");
                    continue;
                }
                match fs::read_to_string(path) {
                    Ok(src) => {
                        let mut snapshot = engine.clone();
                        snapshot.set_current_file(path);
                        match parse_str(&src).and_then(|stmts| snapshot.execute_program(&stmts)) {
                            Ok(outputs) => {
                                engine = snapshot;
                                println!("Loaded `{path}`.");
                                for out in outputs {
                                    println!("{}", out.format_human());
                                }
                            }
                            Err(diag) => eprint!("{}", diag.render(path, &src)),
                        }
                    }
                    Err(err) => eprintln!("error: could not read `{path}`: {err}"),
                }
                continue;
            }
        }

        buffer.push_str(&line);
        buffer.push('\n');

        if !delimiters_balanced(&buffer) {
            continue;
        }

        let source = std::mem::take(&mut buffer);
        let mut snapshot = engine.clone();
        match parse_str(&source).and_then(|stmts| snapshot.execute_program(&stmts)) {
            Ok(outputs) => {
                engine = snapshot;
                for out in outputs {
                    println!("{}", out.format_human());
                }
            }
            Err(diag) => {
                eprint!("{}", diag.render("<repl>", &source));
            }
        }
    }

    Ok(())
}

fn delimiters_balanced(src: &str) -> bool {
    let mut depth: i32 = 0;
    let mut in_quotes = false;
    let mut in_comment = false;
    let mut prev_backslash = false;

    for ch in src.chars() {
        if in_comment {
            if ch == '\n' {
                in_comment = false;
            }
            continue;
        }
        if in_quotes {
            if ch == '"' && !prev_backslash {
                in_quotes = false;
            }
            prev_backslash = ch == '\\' && !prev_backslash;
            continue;
        }
        match ch {
            '#' => in_comment = true,
            '"' => in_quotes = true,
            '[' | '{' | '(' => depth += 1,
            ']' | '}' | ')' => depth -= 1,
            _ => {}
        }
    }

    depth <= 0
}

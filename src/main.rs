pub mod ast;
pub mod engine;
pub mod json;
pub mod lexer;
pub mod lsp;
pub mod parser;
pub mod repl;
#[cfg(test)]
mod tests;

use engine::Engine;
use json::JsonValue;
use parser::parse_str;
use std::env;
use std::fs;
use std::process::ExitCode;

const USAGE: &str = "\
Think v0.2.0 — A minimalist symbolic logic programming language

Usage:
  think <script.th>...          Run one or more Think scripts
  think --inspect <script.th>   Run script and print full Knowledge Base summary
  think --json <script.th>      Run script and emit structured JSON output
  think --graph <script.th>     Export Knowledge Base ontology & relations as Mermaid
  think --dot <script.th>       Export Knowledge Base ontology & relations as Graphviz DOT
  think -i [script.th...]       Start interactive REPL (optionally preloading scripts)
  think --lsp                   Run Language Server Protocol (LSP) server over stdio
  think                         Start interactive REPL

Options:
  -i, --interactive             Enter interactive REPL after running script(s)
  -s, --inspect                 Display Knowledge Base & inferred relations summary
  -j, --json                    Emit results (and KB when --inspect is set) as JSON
  -g, --graph, --mermaid        Emit Knowledge Base graph in Mermaid flowchart format
      --dot                     Emit Knowledge Base graph in Graphviz DOT format
      --lsp                     Start Think Language Server (stdin/stdout)
  -h, --help                    Print this help message
  -V, --version                 Print version
";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum OutputFormat {
    Human,
    Json,
    Mermaid,
    Dot,
}

fn emit_json_error(path: &str, message: &str, line: usize, col: usize, hint: Option<&str>) {
    let mut err_fields = vec![
        ("file", JsonValue::Str(path.to_string())),
        ("message", JsonValue::Str(message.to_string())),
        ("line", JsonValue::Int(line as i64)),
        ("col", JsonValue::Int(col as i64)),
    ];
    if let Some(h) = hint {
        err_fields.push(("hint", JsonValue::Str(h.to_string())));
    }
    let payload = JsonValue::obj(vec![
        ("ok", JsonValue::Bool(false)),
        ("error", JsonValue::obj(err_fields)),
    ]);
    println!("{}", payload.to_string_pretty());
}

fn run_single_file(
    path: &str,
    engine: &mut Engine,
    inspect: bool,
    show_auto_summary: bool,
    format: OutputFormat,
) -> bool {
    let source = match fs::read_to_string(path) {
        Ok(s) => s,
        Err(err) => {
            if format == OutputFormat::Json {
                emit_json_error(path, &format!("failed to read `{path}`: {err}"), 0, 0, None);
            } else {
                eprintln!("error: failed to read `{path}`: {err}");
            }
            return false;
        }
    };

    engine.set_current_file(path);

    let stmts = match parse_str(&source) {
        Ok(s) => s,
        Err(diag) => {
            if format == OutputFormat::Json {
                let file_name = diag
                    .source_override
                    .as_ref()
                    .map(|(n, _)| n.as_str())
                    .unwrap_or(path);
                emit_json_error(
                    file_name,
                    &diag.message,
                    diag.span.line,
                    diag.span.col,
                    diag.hint.as_deref(),
                );
            } else {
                eprint!("{}", diag.render(path, &source));
            }
            return false;
        }
    };

    let outputs = match engine.execute_program(&stmts) {
        Ok(o) => o,
        Err(diag) => {
            if format == OutputFormat::Json {
                let file_name = diag
                    .source_override
                    .as_ref()
                    .map(|(n, _)| n.as_str())
                    .unwrap_or(path);
                emit_json_error(
                    file_name,
                    &diag.message,
                    diag.span.line,
                    diag.span.col,
                    diag.hint.as_deref(),
                );
            } else {
                eprint!("{}", diag.render(path, &source));
            }
            return false;
        }
    };

    match format {
        OutputFormat::Json => {
            let mut root = vec![
                ("ok", JsonValue::Bool(true)),
                ("file", JsonValue::Str(path.to_string())),
                (
                    "outputs",
                    JsonValue::Array(outputs.iter().map(|o| o.to_json()).collect()),
                ),
            ];
            if inspect || outputs.is_empty() {
                if let Ok(kb) = engine.kb_to_json() {
                    root.push(("kb", kb));
                }
            }
            println!("{}", JsonValue::obj(root).to_string_pretty());
        }
        OutputFormat::Mermaid => match engine.format_mermaid() {
            Ok(g) => println!("{g}"),
            Err(diag) => {
                eprint!("{}", diag.render(path, &source));
                return false;
            }
        },
        OutputFormat::Dot => match engine.format_dot() {
            Ok(g) => println!("{g}"),
            Err(diag) => {
                eprint!("{}", diag.render(path, &source));
                return false;
            }
        },
        OutputFormat::Human => {
            if !outputs.is_empty() {
                for out in &outputs {
                    println!("{}", out.format_human());
                }
                if inspect {
                    println!("\n─────────────────────────────────────────");
                    if let Ok(summary) = engine.format_summary() {
                        if !summary.is_empty() {
                            println!("{summary}");
                        }
                    }
                }
            } else if show_auto_summary || inspect {
                if let Ok(summary) = engine.format_summary() {
                    if !summary.is_empty() {
                        println!("{summary}");
                    }
                }
            }
        }
    }

    true
}

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();

    let mut interactive = false;
    let mut inspect = false;
    let mut lsp_mode = false;
    let mut format = OutputFormat::Human;
    let mut script_paths: Vec<String> = Vec::new();

    for arg in &args {
        match arg.as_str() {
            "-h" | "--help" => {
                print!("{USAGE}");
                return ExitCode::SUCCESS;
            }
            "-V" | "--version" => {
                println!("think 0.2.0");
                return ExitCode::SUCCESS;
            }
            "--lsp" => lsp_mode = true,
            "-i" | "--interactive" => interactive = true,
            "-s" | "--inspect" | "--summary" => inspect = true,
            "-j" | "--json" => format = OutputFormat::Json,
            "-g" | "--graph" | "--mermaid" => format = OutputFormat::Mermaid,
            "--dot" | "--graph=dot" => format = OutputFormat::Dot,
            "--graph=mermaid" => format = OutputFormat::Mermaid,
            other if other.starts_with('-') => {
                eprintln!("error: unknown option `{other}`\n\n{USAGE}");
                return ExitCode::from(2);
            }
            path => {
                script_paths.push(path.to_string());
            }
        }
    }

    if lsp_mode {
        if let Err(err) = lsp::run_lsp() {
            eprintln!("error: LSP server failed: {err}");
            return ExitCode::FAILURE;
        }
        return ExitCode::SUCCESS;
    }

    if script_paths.is_empty() {
        interactive = true;
    }

    if interactive {
        let mut engine = Engine::new();
        for path in &script_paths {
            if !run_single_file(path, &mut engine, inspect, false, OutputFormat::Human) {
                return ExitCode::FAILURE;
            }
        }
        if let Err(err) = repl::run_repl(engine) {
            eprintln!("error: REPL I/O error: {err}");
            return ExitCode::FAILURE;
        }
    } else {
        let multi = script_paths.len() > 1 && format == OutputFormat::Human;
        for (idx, path) in script_paths.iter().enumerate() {
            if multi {
                if idx > 0 {
                    println!();
                }
                println!("═══ {path} ═══");
            }
            let mut engine = Engine::new();
            if !run_single_file(path, &mut engine, inspect, true, format) {
                return ExitCode::FAILURE;
            }
        }
    }

    ExitCode::SUCCESS
}

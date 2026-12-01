pub mod ast;
pub mod engine;
pub mod lexer;
pub mod parser;
pub mod repl;
#[cfg(test)]
mod tests;

use engine::Engine;
use parser::parse_str;
use std::env;
use std::fs;
use std::process::ExitCode;

const USAGE: &str = "\
Think v0.1.0 — A minimalist symbolic logic programming language

Usage:
  think <script.th>...          Run one or more Think scripts
  think --inspect <script.th>   Run script and print full Knowledge Base summary
  think -i [script.th...]       Start interactive REPL (optionally preloading scripts)
  think                         Start interactive REPL

Options:
  -i, --interactive             Enter interactive REPL after running script(s)
  -s, --inspect                 Display Knowledge Base & inferred relations summary
  -h, --help                    Print this help message
  -V, --version                 Print version
";

fn run_single_file(path: &str, engine: &mut Engine, inspect: bool, show_auto_summary: bool) -> bool {
    let source = match fs::read_to_string(path) {
        Ok(s) => s,
        Err(err) => {
            eprintln!("error: failed to read `{path}`: {err}");
            return false;
        }
    };

    let stmts = match parse_str(&source) {
        Ok(s) => s,
        Err(diag) => {
            eprint!("{}", diag.render(path, &source));
            return false;
        }
    };

    let outputs = match engine.execute_program(&stmts) {
        Ok(o) => o,
        Err(diag) => {
            eprint!("{}", diag.render(path, &source));
            return false;
        }
    };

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

    true
}

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();

    let mut interactive = false;
    let mut inspect = false;
    let mut script_paths: Vec<String> = Vec::new();

    for arg in &args {
        match arg.as_str() {
            "-h" | "--help" => {
                print!("{USAGE}");
                return ExitCode::SUCCESS;
            }
            "-V" | "--version" => {
                println!("think 0.1.0");
                return ExitCode::SUCCESS;
            }
            "-i" | "--interactive" => interactive = true,
            "-s" | "--inspect" | "--summary" => inspect = true,
            other if other.starts_with('-') => {
                eprintln!("error: unknown option `{other}`\n\n{USAGE}");
                return ExitCode::from(2);
            }
            path => {
                script_paths.push(path.to_string());
            }
        }
    }

    if script_paths.is_empty() {
        interactive = true;
    }

    if interactive {
        let mut engine = Engine::new();
        for path in &script_paths {
            if !run_single_file(path, &mut engine, inspect, false) {
                return ExitCode::FAILURE;
            }
        }
        if let Err(err) = repl::run_repl(engine) {
            eprintln!("error: REPL I/O error: {err}");
            return ExitCode::FAILURE;
        }
    } else {
        let multi = script_paths.len() > 1;
        for (idx, path) in script_paths.iter().enumerate() {
            if multi {
                if idx > 0 {
                    println!();
                }
                println!("═══ {path} ═══");
            }
            let mut engine = Engine::new();
            if !run_single_file(path, &mut engine, inspect, true) {
                return ExitCode::FAILURE;
            }
        }
    }

    ExitCode::SUCCESS
}

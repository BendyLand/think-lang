//! Zero-dependency Language Server Protocol (LSP) server for Think (`think --lsp`).
//! Provides live diagnostics (syntax, unknown symbols, logical contradictions),
//! hover Knowledge Base inspection, go-to-definition, document symbols, and completions.

use crate::engine::{DefKind, Engine};
use crate::json::{parse_json, JsonValue};
use crate::lexer::Diagnostic;
use crate::parser::parse_str;
use std::collections::{HashMap, HashSet};
use std::io::{self, BufRead, Write};
use std::path::{Path, PathBuf};

struct DocState {
    text: String,
    path: Option<PathBuf>,
    engine: Engine,
}

pub fn run_lsp() -> io::Result<()> {
    let stdin = io::stdin();
    let stdout = io::stdout();
    let mut reader = stdin.lock();
    let mut writer = stdout.lock();

    let mut docs: HashMap<String, DocState> = HashMap::new();
    let mut shutdown_requested = false;

    while let Some(msg) = read_rpc_message(&mut reader)? {
        let method = msg.get("method").and_then(|v| v.as_str()).unwrap_or("");
        let id = msg.get("id").cloned();

        match method {
            "initialize" => {
                let result = JsonValue::obj(vec![
                    (
                        "capabilities",
                        JsonValue::obj(vec![
                            ("positionEncoding", JsonValue::Str("utf-16".into())),
                            ("textDocumentSync", JsonValue::Int(1)), // Full sync
                            ("hoverProvider", JsonValue::Bool(true)),
                            ("definitionProvider", JsonValue::Bool(true)),
                            ("documentSymbolProvider", JsonValue::Bool(true)),
                            (
                                "completionProvider",
                                JsonValue::obj(vec![(
                                    "triggerCharacters",
                                    JsonValue::Array(vec![
                                        JsonValue::Str(":".into()),
                                        JsonValue::Str(" ".into()),
                                        JsonValue::Str("{".into()),
                                        JsonValue::Str("[".into()),
                                    ]),
                                )]),
                            ),
                        ]),
                    ),
                    (
                        "serverInfo",
                        JsonValue::obj(vec![
                            ("name", JsonValue::Str("think-lsp".into())),
                            ("version", JsonValue::Str("0.2.0".into())),
                        ]),
                    ),
                ]);
                if let Some(req_id) = id {
                    send_response(&mut writer, req_id, result)?;
                }
            }
            "initialized" => {}
            "shutdown" => {
                shutdown_requested = true;
                if let Some(req_id) = id {
                    send_response(&mut writer, req_id, JsonValue::Null)?;
                }
            }
            "exit" => {
                let _ = shutdown_requested;
                break;
            }
            "textDocument/didOpen" => {
                if let Some(td) = msg.get("params").and_then(|p| p.get("textDocument")) {
                    if let (Some(uri), Some(text)) = (
                        td.get("uri").and_then(|u| u.as_str()),
                        td.get("text").and_then(|t| t.as_str()),
                    ) {
                        update_document(uri, text, &mut docs, &mut writer)?;
                    }
                }
            }
            "textDocument/didChange" => {
                if let Some(params) = msg.get("params") {
                    let uri = params
                        .get("textDocument")
                        .and_then(|td| td.get("uri"))
                        .and_then(|u| u.as_str());
                    let changes = params.get("contentChanges").and_then(|c| c.as_array());
                    if let (Some(uri), Some(changes)) = (uri, changes) {
                        if let Some(last_text) = changes
                            .last()
                            .and_then(|c| c.get("text"))
                            .and_then(|t| t.as_str())
                        {
                            update_document(uri, last_text, &mut docs, &mut writer)?;
                        }
                    }
                }
            }
            "textDocument/didSave" => {
                if let Some(params) = msg.get("params") {
                    let uri = params
                        .get("textDocument")
                        .and_then(|td| td.get("uri"))
                        .and_then(|u| u.as_str());
                    if let Some(uri) = uri {
                        if let Some(text) = params.get("text").and_then(|t| t.as_str()) {
                            update_document(uri, text, &mut docs, &mut writer)?;
                        } else if let Some(existing) = docs.get(uri).map(|d| d.text.clone()) {
                            update_document(uri, &existing, &mut docs, &mut writer)?;
                        }
                    }
                }
            }
            "textDocument/didClose" => {
                if let Some(uri) = msg
                    .get("params")
                    .and_then(|p| p.get("textDocument"))
                    .and_then(|td| td.get("uri"))
                    .and_then(|u| u.as_str())
                {
                    docs.remove(uri);
                    send_notification(
                        &mut writer,
                        "textDocument/publishDiagnostics",
                        JsonValue::obj(vec![
                            ("uri", JsonValue::Str(uri.into())),
                            ("diagnostics", JsonValue::Array(Vec::new())),
                        ]),
                    )?;
                }
            }
            "textDocument/hover" => {
                if let Some(req_id) = id {
                    let resp = handle_hover(&msg, &mut docs);
                    send_response(&mut writer, req_id, resp)?;
                }
            }
            "textDocument/definition" => {
                if let Some(req_id) = id {
                    let resp = handle_definition(&msg, &docs);
                    send_response(&mut writer, req_id, resp)?;
                }
            }
            "textDocument/documentSymbol" => {
                if let Some(req_id) = id {
                    let resp = handle_document_symbols(&msg, &docs);
                    send_response(&mut writer, req_id, resp)?;
                }
            }
            "textDocument/completion" => {
                if let Some(req_id) = id {
                    let resp = handle_completion(&msg, &docs);
                    send_response(&mut writer, req_id, resp)?;
                }
            }
            _ => {
                // Respond to unknown requests so clients never block waiting for a reply
                if let Some(req_id) = id {
                    send_error(&mut writer, req_id, -32601, "Method not found")?;
                }
            }
        }
    }

    Ok(())
}

fn update_document(
    uri: &str,
    text: &str,
    docs: &mut HashMap<String, DocState>,
    writer: &mut impl Write,
) -> io::Result<()> {
    let path = uri_to_path(uri);
    let (engine, diags) = analyze_source(text, path.as_deref());

    let lsp_diags: Vec<JsonValue> = diags
        .into_iter()
        .map(|d| diagnostic_to_lsp(&d, text))
        .collect();

    docs.insert(
        uri.to_string(),
        DocState {
            text: text.to_string(),
            path,
            engine,
        },
    );

    send_notification(
        writer,
        "textDocument/publishDiagnostics",
        JsonValue::obj(vec![
            ("uri", JsonValue::Str(uri.to_string())),
            ("diagnostics", JsonValue::Array(lsp_diags)),
        ]),
    )
}

pub fn analyze_source(text: &str, file_path: Option<&Path>) -> (Engine, Vec<Diagnostic>) {
    let mut engine = Engine::new();
    if let Some(p) = file_path {
        engine.set_current_file(p);
    }

    let mut diags = Vec::new();
    match parse_str(text) {
        Ok(stmts) => {
            for stmt in &stmts {
                let mut snapshot = engine.clone();
                match snapshot.execute_stmt(stmt) {
                    Ok(_) => {
                        engine = snapshot;
                    }
                    Err(diag) => {
                        diags.push(diag);
                    }
                }
            }
            if let Err(diag) = engine.ensure_materialized() {
                diags.push(diag);
            }
        }
        Err(parse_diag) => {
            let err_line = parse_diag.span.line;
            diags.push(parse_diag);

            // Recover valid statements before `err_line` so hover & completions stay live mid-edit!
            if err_line > 1 {
                let prefix: String = text
                    .lines()
                    .take(err_line - 1)
                    .collect::<Vec<_>>()
                    .join("\n");
                if let Ok(stmts) = parse_str(&prefix) {
                    for stmt in &stmts {
                        let mut snapshot = engine.clone();
                        if snapshot.execute_stmt(stmt).is_ok() {
                            engine = snapshot;
                        }
                    }
                    let _ = engine.ensure_materialized();
                }
            }
        }
    }

    (engine, diags)
}

fn diagnostic_to_lsp(diag: &Diagnostic, text: &str) -> JsonValue {
    let line0 = diag.span.line.saturating_sub(1);
    let col0 = diag.span.col.saturating_sub(1);
    let end_col0 = find_token_end_col(text, line0, col0);

    let mut full_msg = diag.message.clone();
    if let Some((other_file, _)) = &diag.source_override {
        full_msg = format!(
            "(in `{other_file}`:{}:{}) {full_msg}",
            diag.span.line, diag.span.col
        );
    }
    if let Some(hint) = &diag.hint {
        full_msg.push_str(&format!("\nhint: {hint}"));
    }

    JsonValue::obj(vec![
        ("range", lsp_range(line0, col0, line0, end_col0)),
        ("severity", JsonValue::Int(1)), // Error
        ("source", JsonValue::Str("think".into())),
        ("message", JsonValue::Str(full_msg)),
    ])
}

fn handle_hover(msg: &JsonValue, docs: &mut HashMap<String, DocState>) -> JsonValue {
    let Some((uri, line, col)) = extract_position(msg) else {
        return JsonValue::Null;
    };
    let Some(doc) = docs.get_mut(&uri) else {
        return JsonValue::Null;
    };
    let Some((word, start_col, end_col)) = word_at_position(&doc.text, line, col) else {
        return JsonValue::Null;
    };

    let markdown = doc
        .engine
        .describe_symbol_markdown(&word)
        .or_else(|| keyword_hover_docs(&word).map(|s| s.to_string()));

    let Some(md) = markdown else {
        return JsonValue::Null;
    };

    JsonValue::obj(vec![
        (
            "contents",
            JsonValue::obj(vec![
                ("kind", JsonValue::Str("markdown".into())),
                ("value", JsonValue::Str(md)),
            ]),
        ),
        ("range", lsp_range(line, start_col, line, end_col)),
    ])
}

fn handle_definition(msg: &JsonValue, docs: &HashMap<String, DocState>) -> JsonValue {
    let Some((uri, line, col)) = extract_position(msg) else {
        return JsonValue::Null;
    };
    let Some(doc) = docs.get(&uri) else {
        return JsonValue::Null;
    };
    let Some((word, _, _)) = word_at_position(&doc.text, line, col) else {
        return JsonValue::Null;
    };
    let Some(def) = doc.engine.symbol_defs().get(&word) else {
        return JsonValue::Null;
    };

    let target_uri = def
        .file
        .as_ref()
        .map(|p| path_to_uri(p))
        .unwrap_or_else(|| uri.clone());
    let line0 = def.span.line.saturating_sub(1);
    let col0 = def.span.col.saturating_sub(1);
    let end_col0 = col0 + def.name.chars().count();

    JsonValue::obj(vec![
        ("uri", JsonValue::Str(target_uri)),
        ("range", lsp_range(line0, col0, line0, end_col0)),
    ])
}

fn handle_document_symbols(msg: &JsonValue, docs: &HashMap<String, DocState>) -> JsonValue {
    let Some(uri) = msg
        .get("params")
        .and_then(|p| p.get("textDocument"))
        .and_then(|td| td.get("uri"))
        .and_then(|u| u.as_str())
    else {
        return JsonValue::Array(Vec::new());
    };
    let Some(doc) = docs.get(uri) else {
        return JsonValue::Array(Vec::new());
    };

    let mut seen = HashSet::new();
    let mut symbols = Vec::new();

    for sym in doc.engine.doc_symbols() {
        // Filter out symbols belonging to a different file if `doc.path` is known
        if let (Some(sym_file), Some(doc_file)) = (&sym.file, &doc.path) {
            if let Ok(canon_doc) = std::fs::canonicalize(doc_file) {
                if sym_file != &canon_doc {
                    continue;
                }
            }
        }
        if !seen.insert((sym.name.clone(), sym.kind as u8)) {
            continue;
        }
        let kind_num = match sym.kind {
            DefKind::Data => 23,     // Struct / Type
            DefKind::Variable => 13, // Variable
            DefKind::Set => 18,      // Array / Set
            DefKind::Concept => 11,  // Interface
            DefKind::Compose => 5,   // Class
            DefKind::Action => 12,   // Function
        };
        let line0 = sym.span.line.saturating_sub(1);
        let col0 = sym.span.col.saturating_sub(1);
        let end_col0 = col0 + sym.name.chars().count();
        let range = lsp_range(line0, col0, line0, end_col0);

        symbols.push(JsonValue::obj(vec![
            ("name", JsonValue::Str(sym.name.clone())),
            ("kind", JsonValue::Int(kind_num)),
            ("range", range.clone()),
            ("selectionRange", range),
        ]));
    }

    JsonValue::Array(symbols)
}

fn handle_completion(msg: &JsonValue, docs: &HashMap<String, DocState>) -> JsonValue {
    let uri = msg
        .get("params")
        .and_then(|p| p.get("textDocument"))
        .and_then(|td| td.get("uri"))
        .and_then(|u| u.as_str());

    let mut items = Vec::new();

    if let Some(doc) = uri.and_then(|u| docs.get(u)) {
        for (label, kind, detail) in doc.engine.completion_items() {
            let lsp_kind = match kind {
                DefKind::Data => 22,     // Struct
                DefKind::Variable => 6,  // Variable
                DefKind::Set => 19,      // Module/Set
                DefKind::Concept => 8,   // Interface
                DefKind::Compose => 7,   // Class
                DefKind::Action => 3,    // Function
            };
            items.push(JsonValue::obj(vec![
                ("label", JsonValue::Str(label)),
                ("kind", JsonValue::Int(lsp_kind)),
                ("detail", JsonValue::Str(detail)),
            ]));
        }
    }

    const KEYWORDS: &[(&str, &str)] = &[
        ("find", "Declarative query: find X in domain where ..."),
        ("where", "Filter clause in find / solve"),
        ("solve", "Synthesize relation: solve rel: dom -> codom where ..."),
        ("given", "Scoped what-if block: given { ... }"),
        ("without", "Retract fact: without x <- label"),
        ("contradicts", "Test contradiction: contradicts { ... }"),
        ("explain", "Step-by-step proof tree"),
        ("assert", "Self-checking assertion"),
        ("possible", "Enumerate valid + compositions"),
        ("use", "Import script: use \"file.th\""),
        ("symmetric", "Symmetric binary relation trait"),
        ("transitive", "Transitive binary relation trait"),
        ("distinct", "Pairwise distinctness modifier"),
        ("all", "Universal quantifier: all X in dom: ..."),
        ("any", "Existential quantifier: any X in dom: ..."),
        ("no", "Negative quantifier: no X in dom: ..."),
        ("one", "Unique quantifier: one X in dom: ..."),
        ("and", "Logical conjunction"),
        ("or", "Logical disjunction"),
        ("not", "Logical negation"),
        ("xor", "Exclusive disjunction"),
        ("in", "Domain / set membership"),
    ];

    for (kw, detail) in KEYWORDS {
        items.push(JsonValue::obj(vec![
            ("label", JsonValue::Str((*kw).into())),
            ("kind", JsonValue::Int(14)), // Keyword
            ("detail", JsonValue::Str((*detail).into())),
        ]));
    }

    JsonValue::Array(items)
}

fn keyword_hover_docs(word: &str) -> Option<&'static str> {
    match word {
        "given" => Some("**`given { ... }`** — Scoped hypothetical (*what-if*) block.\n\nForks the Knowledge Base, runs temporary facts/retractions (`without`) and queries inside `{ ... }`, then rolls back cleanly."),
        "without" => Some("**`without`** — Retracts a direct label (`without alice <- associate`) or ground action fact (`without edge: a -> b`), typically inside a `given { ... }` scenario."),
        "contradicts" => Some("**`contradicts { ... }`** — Evaluates to `true` iff executing `{ ... }` in a forked Knowledge Base violates a constraint or composition rule."),
        "solve" => Some("**`solve rel: domain -> [distinct] codomain where <expr>`** — Synthesizes a relation mapping each element of `domain` to `codomain` satisfying `<expr>` and all global constraints."),
        "symmetric" => Some("**`symmetric <action>`** — Declares a binary relation as symmetric (`R: A -> B` implies `R: B -> A`)."),
        "transitive" => Some("**`transitive <action>`** — Declares a binary relation as transitive (`R: A -> B` and `R: B -> C` implies `R: A -> C`)."),
        "use" => Some("**`use \"path.th\"`** — Imports declarations, facts, and rules from another `.th` file (resolved relative to the current script)."),
        "no" | "none" => Some("**`no X in domain: <expr>`** — Holds iff zero elements in `domain` satisfy `<expr>`."),
        "one" => Some("**`one X in domain: <expr>`** — Exact uniqueness quantifier; holds iff exactly one element in `domain` satisfies `<expr>`."),
        _ => None,
    }
}

// ---- Position & URI Utilities ----

fn extract_position(msg: &JsonValue) -> Option<(String, usize, usize)> {
    let params = msg.get("params")?;
    let uri = params
        .get("textDocument")?
        .get("uri")?
        .as_str()?
        .to_string();
    let pos = params.get("position")?;
    let line = pos.get("line")?.as_usize()?;
    let col = pos.get("character")?.as_usize()?;
    Some((uri, line, col))
}

fn word_at_position(text: &str, line0: usize, col0: usize) -> Option<(String, usize, usize)> {
    let line_str = text.lines().nth(line0)?;
    let chars: Vec<char> = line_str.chars().collect();
    if chars.is_empty() {
        return None;
    }
    let idx = col0.min(chars.len().saturating_sub(1));

    let is_word_char = |i: usize| -> bool {
        let c = chars[i];
        if c.is_ascii_alphanumeric() || c == '_' {
            return true;
        }
        if c == '-'
            && i > 0
            && i + 1 < chars.len()
            && (chars[i - 1].is_ascii_alphanumeric() || chars[i - 1] == '_')
            && (chars[i + 1].is_ascii_alphanumeric() || chars[i + 1] == '_')
        {
            return true;
        }
        false
    };

    if !is_word_char(idx) {
        if idx > 0 && is_word_char(idx - 1) {
            return extract_span(&chars, idx - 1, &is_word_char);
        }
        return None;
    }
    extract_span(&chars, idx, &is_word_char)
}

fn extract_span(
    chars: &[char],
    pivot: usize,
    is_word_char: &dyn Fn(usize) -> bool,
) -> Option<(String, usize, usize)> {
    let mut start = pivot;
    while start > 0 && is_word_char(start - 1) {
        start -= 1;
    }
    let mut end = pivot + 1;
    while end < chars.len() && is_word_char(end) {
        end += 1;
    }
    let word: String = chars[start..end].iter().collect();
    Some((word, start, end))
}

fn find_token_end_col(text: &str, line0: usize, col0: usize) -> usize {
    let Some(line_str) = text.lines().nth(line0) else {
        return col0 + 1;
    };
    let chars: Vec<char> = line_str.chars().collect();
    if col0 >= chars.len() {
        return col0 + 1;
    }
    let mut end = col0 + 1;
    while end < chars.len()
        && (chars[end].is_ascii_alphanumeric() || chars[end] == '_' || chars[end] == '-')
    {
        end += 1;
    }
    end
}

fn lsp_range(start_line: usize, start_col: usize, end_line: usize, end_col: usize) -> JsonValue {
    JsonValue::obj(vec![
        (
            "start",
            JsonValue::obj(vec![
                ("line", JsonValue::Int(start_line as i64)),
                ("character", JsonValue::Int(start_col as i64)),
            ]),
        ),
        (
            "end",
            JsonValue::obj(vec![
                ("line", JsonValue::Int(end_line as i64)),
                ("character", JsonValue::Int(end_col as i64)),
            ]),
        ),
    ])
}

fn uri_to_path(uri: &str) -> Option<PathBuf> {
    let raw = uri.strip_prefix("file://")?;
    let mut bytes = Vec::with_capacity(raw.len());
    let b = raw.as_bytes();
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            if let Ok(hex_str) = std::str::from_utf8(&b[i + 1..i + 3]) {
                if let Ok(val) = u8::from_str_radix(hex_str, 16) {
                    bytes.push(val);
                    i += 3;
                    continue;
                }
            }
        }
        bytes.push(b[i]);
        i += 1;
    }
    String::from_utf8(bytes).ok().map(PathBuf::from)
}

fn path_to_uri(path: &Path) -> String {
    let s = path.to_string_lossy();
    let mut encoded = String::from("file://");
    for ch in s.chars() {
        match ch {
            ' ' => encoded.push_str("%20"),
            '#' => encoded.push_str("%23"),
            '%' => encoded.push_str("%25"),
            c => encoded.push(c),
        }
    }
    encoded
}

// ---- JSON-RPC 2.0 Framing ----

fn read_rpc_message(reader: &mut impl BufRead) -> io::Result<Option<JsonValue>> {
    let mut content_length: Option<usize> = None;
    let mut line = String::new();

    loop {
        line.clear();
        let n = reader.read_line(&mut line)?;
        if n == 0 {
            return Ok(None); // EOF
        }
        let trimmed = line.trim();
        if trimmed.is_empty() {
            break;
        }
        if let Some((k, v)) = trimmed.split_once(':') {
            if k.trim().eq_ignore_ascii_case("content-length") {
                content_length = v.trim().parse::<usize>().ok();
            }
        }
    }

    let Some(len) = content_length else {
        return Ok(None);
    };
    let mut buf = vec![0u8; len];
    reader.read_exact(&mut buf)?;
    let body = String::from_utf8(buf)
        .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
    parse_json(&body)
        .map(Some)
        .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))
}

fn send_rpc_payload(writer: &mut impl Write, payload: &JsonValue) -> io::Result<()> {
    let body = payload.to_string_compact();
    write!(
        writer,
        "Content-Length: {}\r\n\r\n{}",
        body.len(),
        body
    )?;
    writer.flush()
}

fn send_response(writer: &mut impl Write, id: JsonValue, result: JsonValue) -> io::Result<()> {
    send_rpc_payload(
        writer,
        &JsonValue::obj(vec![
            ("jsonrpc", JsonValue::Str("2.0".into())),
            ("id", id),
            ("result", result),
        ]),
    )
}

fn send_error(
    writer: &mut impl Write,
    id: JsonValue,
    code: i64,
    message: &str,
) -> io::Result<()> {
    send_rpc_payload(
        writer,
        &JsonValue::obj(vec![
            ("jsonrpc", JsonValue::Str("2.0".into())),
            ("id", id),
            (
                "error",
                JsonValue::obj(vec![
                    ("code", JsonValue::Int(code)),
                    ("message", JsonValue::Str(message.into())),
                ]),
            ),
        ]),
    )
}

fn send_notification(
    writer: &mut impl Write,
    method: &str,
    params: JsonValue,
) -> io::Result<()> {
    send_rpc_payload(
        writer,
        &JsonValue::obj(vec![
            ("jsonrpc", JsonValue::Str("2.0".into())),
            ("method", JsonValue::Str(method.into())),
            ("params", params),
        ]),
    )
}

use crate::ast::Span;
use std::fmt;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TokenKind {
    Ident(String),
    // Keywords
    And,
    Or,
    Not,
    Xor,
    Distinct,
    In,
    Is,
    From,
    All,
    Any,
    No,
    One,
    Find,
    Where,
    Check,
    Explain,
    Assert,
    Possible,
    Use,
    Given,
    Without,
    Contradicts,
    Solve,
    Symmetric,
    Transitive,
    // Operators & symbols
    LeftArrow,  // <-
    RightArrow, // ->
    FatArrow,   // =>
    EqEq,       // ==
    NotEq,      // !=
    LtEq,       // <=
    GtEq,       // >=
    Lt,         // <
    Gt,         // >
    Assign,     // =
    Plus,       // +
    Pipe,       // |
    Amp,        // &
    Backslash,  // \
    Colon,      // :
    Question,   // ?
    Comma,      // ,
    Semi,       // ;
    LBracket,   // [
    RBracket,   // ]
    LBrace,     // {
    RBrace,     // }
    LParen,     // (
    RParen,     // )
    Newline,
    Eof,
}

impl fmt::Display for TokenKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            TokenKind::Ident(s) => write!(f, "`{s}`"),
            TokenKind::And => write!(f, "`and`"),
            TokenKind::Or => write!(f, "`or`"),
            TokenKind::Not => write!(f, "`not`"),
            TokenKind::Xor => write!(f, "`xor`"),
            TokenKind::Distinct => write!(f, "`distinct`"),
            TokenKind::In => write!(f, "`in`"),
            TokenKind::Is => write!(f, "`is`"),
            TokenKind::From => write!(f, "`from`"),
            TokenKind::All => write!(f, "`all`"),
            TokenKind::Any => write!(f, "`any`"),
            TokenKind::No => write!(f, "`no`"),
            TokenKind::One => write!(f, "`one`"),
            TokenKind::Find => write!(f, "`find`"),
            TokenKind::Where => write!(f, "`where`"),
            TokenKind::Check => write!(f, "`check`"),
            TokenKind::Explain => write!(f, "`explain`"),
            TokenKind::Assert => write!(f, "`assert`"),
            TokenKind::Possible => write!(f, "`possible`"),
            TokenKind::Use => write!(f, "`use`"),
            TokenKind::Given => write!(f, "`given`"),
            TokenKind::Without => write!(f, "`without`"),
            TokenKind::Contradicts => write!(f, "`contradicts`"),
            TokenKind::Solve => write!(f, "`solve`"),
            TokenKind::Symmetric => write!(f, "`symmetric`"),
            TokenKind::Transitive => write!(f, "`transitive`"),
            TokenKind::LeftArrow => write!(f, "`<-`"),
            TokenKind::RightArrow => write!(f, "`->`"),
            TokenKind::FatArrow => write!(f, "`=>`"),
            TokenKind::EqEq => write!(f, "`==`"),
            TokenKind::NotEq => write!(f, "`!=`"),
            TokenKind::LtEq => write!(f, "`<=`"),
            TokenKind::GtEq => write!(f, "`>=`"),
            TokenKind::Lt => write!(f, "`<`"),
            TokenKind::Gt => write!(f, "`>`"),
            TokenKind::Assign => write!(f, "`=`"),
            TokenKind::Plus => write!(f, "`+`"),
            TokenKind::Pipe => write!(f, "`|`"),
            TokenKind::Amp => write!(f, "`&`"),
            TokenKind::Backslash => write!(f, "`\\`"),
            TokenKind::Colon => write!(f, "`:`"),
            TokenKind::Question => write!(f, "`?`"),
            TokenKind::Comma => write!(f, "`,`"),
            TokenKind::Semi => write!(f, "`;`"),
            TokenKind::LBracket => write!(f, "`[`"),
            TokenKind::RBracket => write!(f, "`]`"),
            TokenKind::LBrace => write!(f, "`{{`"),
            TokenKind::RBrace => write!(f, "`}}`"),
            TokenKind::LParen => write!(f, "`(`"),
            TokenKind::RParen => write!(f, "`)`"),
            TokenKind::Newline => write!(f, "newline"),
            TokenKind::Eof => write!(f, "end of file"),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Token {
    pub kind: TokenKind,
    pub span: Span,
}

#[derive(Debug, Clone)]
pub struct Diagnostic {
    pub message: String,
    pub span: Span,
    pub hint: Option<String>,
    pub is_contradiction: bool,
    pub source_override: Option<(String, String)>,
}

impl Diagnostic {
    pub fn new(message: impl Into<String>, span: Span) -> Self {
        Self {
            message: message.into(),
            span,
            hint: None,
            is_contradiction: false,
            source_override: None,
        }
    }

    pub fn contradiction(message: impl Into<String>, span: Span) -> Self {
        Self {
            message: message.into(),
            span,
            hint: None,
            is_contradiction: true,
            source_override: None,
        }
    }

    pub fn with_hint(mut self, hint: impl Into<String>) -> Self {
        self.hint = Some(hint.into());
        self
    }

    pub fn with_source_if_unset(mut self, name: impl Into<String>, src: impl Into<String>) -> Self {
        if self.source_override.is_none() {
            self.source_override = Some((name.into(), src.into()));
        }
        self
    }

    pub fn render(&self, default_source_name: &str, default_source: &str) -> String {
        let (source_name, source) = match &self.source_override {
            Some((n, s)) => (n.as_str(), s.as_str()),
            None => (default_source_name, default_source),
        };
        let mut out = format!(
            "error: {}\n  --> {}:{}:{}\n",
            self.message, source_name, self.span.line, self.span.col
        );
        if self.span.line > 0 {
            if let Some(line_str) = source.lines().nth(self.span.line - 1) {
                let line_num = self.span.line.to_string();
                let pad = " ".repeat(line_num.len());
                out.push_str(&format!("   {pad} |\n"));
                out.push_str(&format!("   {line_num} | {line_str}\n"));
                let caret_offset = self.span.col.saturating_sub(1);
                out.push_str(&format!("   {pad} | {}^\n", " ".repeat(caret_offset)));
            }
        }
        if let Some(hint) = &self.hint {
            out.push_str(&format!("   = hint: {hint}\n"));
        }
        out
    }
}

fn is_ident_start(ch: char) -> bool {
    ch.is_ascii_alphabetic() || ch == '_'
}

fn is_ident_continue(ch: char) -> bool {
    ch.is_ascii_alphanumeric() || ch == '_'
}

pub fn lex(source: &str) -> Result<Vec<Token>, Diagnostic> {
    let chars: Vec<char> = source.chars().collect();
    let mut pos = 0;
    let mut line = 1;
    let mut col = 1;
    let mut tokens = Vec::new();

    // Support executable shebangs (`#!/usr/bin/env think`)
    if chars.starts_with(&['#', '!']) {
        while pos < chars.len() && chars[pos] != '\n' {
            pos += 1;
            col += 1;
        }
    }

    while pos < chars.len() {
        let ch = chars[pos];
        let span = Span::new(line, col);

        match ch {
            ' ' | '\t' | '\r' => {
                pos += 1;
                col += 1;
            }
            '\n' => {
                if !matches!(
                    tokens.last().map(|t: &Token| &t.kind),
                    Some(TokenKind::Newline) | None
                ) {
                    tokens.push(Token {
                        kind: TokenKind::Newline,
                        span,
                    });
                }
                pos += 1;
                line += 1;
                col = 1;
            }
            '#' => {
                while pos < chars.len() && chars[pos] != '\n' {
                    pos += 1;
                    col += 1;
                }
            }
            '"' => {
                pos += 1;
                col += 1;
                let mut buf = String::new();
                let mut closed = false;
                while pos < chars.len() {
                    let c = chars[pos];
                    if c == '"' {
                        pos += 1;
                        col += 1;
                        closed = true;
                        break;
                    }
                    if c == '\n' {
                        return Err(Diagnostic::new(
                            "unterminated quoted data literal",
                            span,
                        ));
                    }
                    if c == '\\' && pos + 1 < chars.len() {
                        pos += 1;
                        col += 1;
                        buf.push(chars[pos]);
                    } else {
                        buf.push(c);
                    }
                    pos += 1;
                    col += 1;
                }
                if !closed {
                    return Err(Diagnostic::new("unterminated quoted data literal", span));
                }
                if buf.is_empty() {
                    return Err(Diagnostic::new("data literal cannot be empty", span));
                }
                tokens.push(Token {
                    kind: TokenKind::Ident(buf),
                    span,
                });
            }
            '<' => {
                if pos + 1 < chars.len() && chars[pos + 1] == '-' {
                    tokens.push(Token {
                        kind: TokenKind::LeftArrow,
                        span,
                    });
                    pos += 2;
                    col += 2;
                } else if pos + 1 < chars.len() && chars[pos + 1] == '=' {
                    tokens.push(Token {
                        kind: TokenKind::LtEq,
                        span,
                    });
                    pos += 2;
                    col += 2;
                } else {
                    tokens.push(Token {
                        kind: TokenKind::Lt,
                        span,
                    });
                    pos += 1;
                    col += 1;
                }
            }
            '-' => {
                if pos + 1 < chars.len() && chars[pos + 1] == '>' {
                    tokens.push(Token {
                        kind: TokenKind::RightArrow,
                        span,
                    });
                    pos += 2;
                    col += 2;
                } else {
                    return Err(Diagnostic::new(
                        "unexpected `-` (Think has no numeric primitives; did you mean `->`, `<-`, or `\\` for set difference?)",
                        span,
                    ));
                }
            }
            '=' => {
                if pos + 1 < chars.len() && chars[pos + 1] == '=' {
                    tokens.push(Token {
                        kind: TokenKind::EqEq,
                        span,
                    });
                    pos += 2;
                    col += 2;
                } else if pos + 1 < chars.len() && chars[pos + 1] == '>' {
                    tokens.push(Token {
                        kind: TokenKind::FatArrow,
                        span,
                    });
                    pos += 2;
                    col += 2;
                } else {
                    tokens.push(Token {
                        kind: TokenKind::Assign,
                        span,
                    });
                    pos += 1;
                    col += 1;
                }
            }
            '!' => {
                if pos + 1 < chars.len() && chars[pos + 1] == '=' {
                    tokens.push(Token {
                        kind: TokenKind::NotEq,
                        span,
                    });
                    pos += 2;
                    col += 2;
                } else {
                    return Err(Diagnostic::new(
                        "unexpected `!` (use `not` for logical negation or `!=` for inequality)",
                        span,
                    ));
                }
            }
            '>' => {
                if pos + 1 < chars.len() && chars[pos + 1] == '=' {
                    tokens.push(Token {
                        kind: TokenKind::GtEq,
                        span,
                    });
                    pos += 2;
                    col += 2;
                } else {
                    tokens.push(Token {
                        kind: TokenKind::Gt,
                        span,
                    });
                    pos += 1;
                    col += 1;
                }
            }
            '+' => {
                tokens.push(Token {
                    kind: TokenKind::Plus,
                    span,
                });
                pos += 1;
                col += 1;
            }
            '|' => {
                tokens.push(Token {
                    kind: TokenKind::Pipe,
                    span,
                });
                pos += 1;
                col += 1;
            }
            '&' => {
                tokens.push(Token {
                    kind: TokenKind::Amp,
                    span,
                });
                pos += 1;
                col += 1;
            }
            '\\' => {
                tokens.push(Token {
                    kind: TokenKind::Backslash,
                    span,
                });
                pos += 1;
                col += 1;
            }
            ':' => {
                tokens.push(Token {
                    kind: TokenKind::Colon,
                    span,
                });
                pos += 1;
                col += 1;
            }
            '?' => {
                tokens.push(Token {
                    kind: TokenKind::Question,
                    span,
                });
                pos += 1;
                col += 1;
            }
            ',' => {
                tokens.push(Token {
                    kind: TokenKind::Comma,
                    span,
                });
                pos += 1;
                col += 1;
            }
            ';' => {
                tokens.push(Token {
                    kind: TokenKind::Semi,
                    span,
                });
                pos += 1;
                col += 1;
            }
            '[' => {
                tokens.push(Token {
                    kind: TokenKind::LBracket,
                    span,
                });
                pos += 1;
                col += 1;
            }
            ']' => {
                tokens.push(Token {
                    kind: TokenKind::RBracket,
                    span,
                });
                pos += 1;
                col += 1;
            }
            '{' => {
                tokens.push(Token {
                    kind: TokenKind::LBrace,
                    span,
                });
                pos += 1;
                col += 1;
            }
            '}' => {
                tokens.push(Token {
                    kind: TokenKind::RBrace,
                    span,
                });
                pos += 1;
                col += 1;
            }
            '(' => {
                tokens.push(Token {
                    kind: TokenKind::LParen,
                    span,
                });
                pos += 1;
                col += 1;
            }
            ')' => {
                tokens.push(Token {
                    kind: TokenKind::RParen,
                    span,
                });
                pos += 1;
                col += 1;
            }
            c if is_ident_start(c) || c.is_ascii_digit() => {
                // Allow symbolic atoms starting with digits too (e.g. `level1` or `1st_floor` or `room101`)!
                let mut ident = String::new();
                while pos < chars.len() {
                    let cur = chars[pos];
                    if is_ident_continue(cur) {
                        ident.push(cur);
                        pos += 1;
                        col += 1;
                    } else if cur == '-'
                        && pos + 1 < chars.len()
                        && is_ident_continue(chars[pos + 1])
                    {
                        ident.push(cur);
                        pos += 1;
                        col += 1;
                    } else {
                        break;
                    }
                }
                let kind = match ident.as_str() {
                    "and" => TokenKind::And,
                    "or" => TokenKind::Or,
                    "not" => TokenKind::Not,
                    "xor" => TokenKind::Xor,
                    "distinct" => TokenKind::Distinct,
                    "in" => TokenKind::In,
                    "is" => TokenKind::Is,
                    "from" => TokenKind::From,
                    "all" => TokenKind::All,
                    "any" => TokenKind::Any,
                    "no" | "none" => TokenKind::No,
                    "one" => TokenKind::One,
                    "find" | "select" => TokenKind::Find,
                    "where" => TokenKind::Where,
                    "check" => TokenKind::Check,
                    "explain" => TokenKind::Explain,
                    "assert" => TokenKind::Assert,
                    "possible" => TokenKind::Possible,
                    "use" => TokenKind::Use,
                    "given" => TokenKind::Given,
                    "without" => TokenKind::Without,
                    "contradicts" => TokenKind::Contradicts,
                    "solve" => TokenKind::Solve,
                    "symmetric" => TokenKind::Symmetric,
                    "transitive" => TokenKind::Transitive,
                    _ => TokenKind::Ident(ident),
                };
                tokens.push(Token { kind, span });
            }
            other => {
                return Err(Diagnostic::new(
                    format!("unexpected character `{other}`"),
                    span,
                ));
            }
        }
    }

    tokens.push(Token {
        kind: TokenKind::Eof,
        span: Span::new(line, col),
    });

    Ok(tokens)
}

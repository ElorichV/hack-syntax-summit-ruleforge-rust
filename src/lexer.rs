use crate::diagnostic::{Diagnostic, Span};

#[derive(Debug, Clone, PartialEq)]
pub enum Kind {
    Rule,
    Severity,
    When,
    Alert,
    Schema,
    And,
    Or,
    Not,
    In,
    Contains,
    True,
    False,
    Low,
    Medium,
    High,
    Critical,
    TyNumber,
    TyString,
    TyBool,
    Any,
    Ident(String),
    Text(Vec<(char, Span)>),
    Number(f64),
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
    Plus,
    Minus,
    Star,
    Slash,
    LBrace,
    RBrace,
    LParen,
    RParen,
    LBracket,
    RBracket,
    Colon,
    Comma,
    Dot,
    End,
}

#[derive(Debug)]
pub struct Token {
    pub kind: Kind,
    pub span: Span,
}

pub fn ident_start(c: char) -> bool {
    c.is_ascii_alphabetic() || c == '_'
}
pub fn ident_continue(c: char) -> bool {
    ident_start(c) || c.is_ascii_digit()
}

pub(crate) fn keyword(s: &str) -> Option<Kind> {
    Some(match s {
        "rule" => Kind::Rule,
        "severity" => Kind::Severity,
        "when" => Kind::When,
        "alert" => Kind::Alert,
        "schema" => Kind::Schema,
        "and" => Kind::And,
        "or" => Kind::Or,
        "not" => Kind::Not,
        "in" => Kind::In,
        "contains" => Kind::Contains,
        "true" => Kind::True,
        "false" => Kind::False,
        "low" => Kind::Low,
        "medium" => Kind::Medium,
        "high" => Kind::High,
        "critical" => Kind::Critical,
        "number" => Kind::TyNumber,
        "string" => Kind::TyString,
        "bool" => Kind::TyBool,
        "any" => Kind::Any,
        _ => return None,
    })
}

pub fn lex(source: &str) -> Result<Vec<Token>, Diagnostic> {
    let mut lexer = Lexer {
        chars: source.chars().peekable(),
        line: 1,
        col: 1,
    };
    let mut tokens = Vec::new();
    while let Some(c) = lexer.peek() {
        if c.is_whitespace() {
            lexer.bump();
            continue;
        }
        if c == '#' {
            while lexer.peek().is_some_and(|ch| ch != '\n') {
                lexer.bump();
            }
            continue;
        }
        let mut span = lexer.span();
        lexer.bump();
        let kind = match c {
            '{' => Kind::LBrace,
            '}' => Kind::RBrace,
            '(' => Kind::LParen,
            ')' => Kind::RParen,
            '[' => Kind::LBracket,
            ']' => Kind::RBracket,
            ':' => Kind::Colon,
            ',' => Kind::Comma,
            '.' => Kind::Dot,
            '+' => Kind::Plus,
            '-' => Kind::Minus,
            '*' => Kind::Star,
            '/' => Kind::Slash,
            '=' if lexer.take('=') => Kind::Eq,
            '!' if lexer.take('=') => Kind::Ne,
            '<' => {
                if lexer.take('=') {
                    Kind::Le
                } else {
                    Kind::Lt
                }
            }
            '>' => {
                if lexer.take('=') {
                    Kind::Ge
                } else {
                    Kind::Gt
                }
            }
            '"' => Kind::Text(lexer.string(span)?),
            c if ident_start(c) => {
                let mut s = String::from(c);
                lexer.collect(&mut s, ident_continue);
                keyword(&s).unwrap_or(Kind::Ident(s))
            }
            c if c.is_ascii_digit() => {
                let mut s = String::from(c);
                lexer.collect(&mut s, |ch| ch.is_ascii_digit());
                if lexer.take('.') {
                    s.push('.');
                    if !lexer.peek().is_some_and(|ch| ch.is_ascii_digit()) {
                        return Err(Diagnostic::new(
                            "L003",
                            lexer.span(),
                            "missing fractional digits",
                            "Add a digit after the decimal point.",
                        ));
                    }
                    lexer.collect(&mut s, |ch| ch.is_ascii_digit());
                }
                let value = s
                    .parse::<f64>()
                    .ok()
                    .filter(|n| n.is_finite())
                    .ok_or_else(|| {
                        Diagnostic::new(
                            "L003",
                            span,
                            "number is out of range",
                            "Use a smaller finite number.",
                        )
                    })?;
                Kind::Number(value)
            }
            _ => {
                return Err(Diagnostic::new(
                    "L001",
                    span,
                    format!("unexpected character {c:?}"),
                    match c {
                        '=' => "Use '==' for equality.",
                        '!' => "Use '!=' for inequality or 'not' for negation.",
                        _ => "Remove the character or put it inside a string.",
                    },
                ))
            }
        };
        span.len = lexer.col - span.col;
        tokens.push(Token { kind, span });
    }
    tokens.push(Token {
        kind: Kind::End,
        span: lexer.span(),
    });
    Ok(tokens)
}

struct Lexer<'a> {
    chars: std::iter::Peekable<std::str::Chars<'a>>,
    line: usize,
    col: usize,
}

impl Lexer<'_> {
    fn span(&self) -> Span {
        Span {
            line: self.line,
            col: self.col,
            len: 1,
        }
    }
    fn peek(&mut self) -> Option<char> {
        self.chars.peek().copied()
    }
    fn bump(&mut self) -> Option<char> {
        let c = self.chars.next()?;
        if c == '\n' {
            self.line += 1;
            self.col = 1;
        } else {
            self.col += 1;
        }
        Some(c)
    }
    fn take(&mut self, c: char) -> bool {
        if self.peek() == Some(c) {
            self.bump();
            true
        } else {
            false
        }
    }
    fn collect(&mut self, s: &mut String, test: impl Fn(char) -> bool) {
        while let Some(c) = self.peek().filter(|c| test(*c)) {
            self.bump();
            s.push(c);
        }
    }
    fn string(&mut self, opening: Span) -> Result<Vec<(char, Span)>, Diagnostic> {
        let mut out = Vec::new();
        while let Some(c) = self.peek().filter(|&c| c != '\n' && c != '\r') {
            let span = self.span();
            self.bump();
            let decoded = match c {
                '"' => return Ok(out),
                '\\' => match self.peek() {
                    Some('\n' | '\r') | None => break,
                    Some(_) => match self.bump() {
                        Some('n') => '\n',
                        Some('r') => '\r',
                        Some('t') => '\t',
                        Some('"') => '"',
                        Some('\\') => '\\',
                        _ => {
                            return Err(Diagnostic::new(
                                "L004",
                                span,
                                "unknown string escape",
                                r#"Use \n, \r, \t, \", or \\."#,
                            ))
                        }
                    },
                },
                c => c,
            };
            out.push((decoded, span));
        }
        Err(Diagnostic::new(
            "L002",
            opening,
            "unterminated string",
            "Close the string with a double quote on this line.",
        ))
    }
}

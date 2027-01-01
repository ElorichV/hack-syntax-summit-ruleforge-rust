use crate::ast::*;
use crate::diagnostic::{closest, Diagnostic, Span};
use crate::lexer::{ident_continue, ident_start, keyword, lex, Kind, Token};

pub fn parse(source: &str) -> Result<Program, Diagnostic> {
    Parser {
        tokens: lex(source)?.into_iter().peekable(),
        budget: 0,
    }
    .program()
}

struct Parser {
    tokens: std::iter::Peekable<std::vec::IntoIter<Token>>,
    budget: usize,
}

type SpannedText = (Vec<(char, Span)>, Span);

impl Parser {
    fn current(&mut self) -> &Token {
        self.tokens.peek().expect("end sentinel")
    }

    fn take(&mut self, kind: Kind) -> bool {
        if self.current().kind == kind {
            self.tokens.next();
            true
        } else {
            false
        }
    }

    fn expected(&mut self, label: &str, hint: &str, choices: &[&str]) -> Diagnostic {
        let token = self.current();
        let suggestion = match &token.kind {
            Kind::Ident(word) => closest(word, choices.iter().copied()),
            _ => None,
        };
        Diagnostic::new(
            "P001",
            token.span,
            format!("expected {label}"),
            suggestion.map_or_else(|| hint.to_owned(), |word| format!("Did you mean '{word}'?")),
        )
    }

    fn require(
        &mut self,
        kind: Kind,
        label: &str,
        hint: &str,
        choices: &[&str],
    ) -> Result<(), Diagnostic> {
        if self.take(kind) {
            Ok(())
        } else {
            Err(self.expected(label, hint, choices))
        }
    }

    fn keyword(&mut self, kind: Kind, label: &str) -> Result<(), Diagnostic> {
        self.require(
            kind,
            &format!("'{label}'"),
            &format!("Add the '{label}' keyword here."),
            &[label],
        )
    }

    fn symbol(&mut self, kind: Kind, label: &str) -> Result<(), Diagnostic> {
        self.require(
            kind,
            &format!("'{label}'"),
            &format!("Add '{label}' here."),
            &[],
        )
    }

    fn text(&mut self) -> Result<SpannedText, Diagnostic> {
        if let Some(Token {
            kind: Kind::Text(chars),
            span,
        }) = self
            .tokens
            .next_if(|token| matches!(token.kind, Kind::Text(_)))
        {
            return Ok((chars, span));
        }
        Err(self.expected("a quoted string", "Wrap the text in double quotes.", &[]))
    }

    fn identifier(&mut self) -> Result<String, Diagnostic> {
        if let Some(Token {
            kind: Kind::Ident(name),
            ..
        }) = self
            .tokens
            .next_if(|token| matches!(token.kind, Kind::Ident(_)))
        {
            return Ok(name);
        }
        Err(self.expected(
            "a field name",
            "Use a non-keyword identifier such as account_id.",
            &[],
        ))
    }

    fn path(&mut self) -> Result<(String, Span), Diagnostic> {
        let span = self.current().span;
        let mut path = self.identifier()?;
        while self.take(Kind::Dot) {
            path.push('.');
            path.push_str(&self.identifier()?);
        }
        Ok((path, span))
    }

    fn program(&mut self) -> Result<Program, Diagnostic> {
        let schema = if self.take(Kind::Schema) {
            Some(self.schema()?)
        } else {
            None
        };
        let mut rules = Vec::new();
        while self.current().kind != Kind::End {
            if !self.take(Kind::Rule) {
                let choices: &[&str] = if schema.is_none() && rules.is_empty() {
                    &["rule", "schema"]
                } else {
                    &["rule"]
                };
                return Err(self.expected(
                    "'rule'",
                    "Start a new rule with the 'rule' keyword.",
                    choices,
                ));
            }
            rules.push(self.rule()?);
        }
        Ok(Program { schema, rules })
    }

    fn schema(&mut self) -> Result<SchemaDecl, Diagnostic> {
        self.symbol(Kind::LBrace, "{")?;
        let mut fields = Vec::new();
        if !self.take(Kind::RBrace) {
            loop {
                let (path, span) = self.path()?;
                self.symbol(Kind::Colon, ":")?;
                let ty = match self.current().kind {
                    Kind::TyNumber => Type::Number,
                    Kind::TyString => Type::String,
                    Kind::TyBool => Type::Bool,
                    Kind::Any => Type::Any,
                    _ => {
                        return Err(self.expected(
                            "a field type",
                            "Use number, string, bool, or any.",
                            &["number", "string", "bool", "any"],
                        ))
                    }
                };
                self.tokens.next();
                fields.push(FieldDecl { path, ty, span });
                if !self.take(Kind::Comma) || self.current().kind == Kind::RBrace {
                    break;
                }
            }
            self.symbol(Kind::RBrace, "}")?;
        }
        Ok(SchemaDecl { fields })
    }

    fn rule(&mut self) -> Result<Rule, Diagnostic> {
        let (name, span) = self.text()?;
        self.keyword(Kind::Severity, "severity")?;
        let severity = match self.current().kind {
            Kind::Low => Severity::Low,
            Kind::Medium => Severity::Medium,
            Kind::High => Severity::High,
            Kind::Critical => Severity::Critical,
            _ => {
                return Err(self.expected(
                    "a severity",
                    "Use low, medium, high, or critical.",
                    &["low", "medium", "high", "critical"],
                ))
            }
        };
        self.tokens.next();
        self.symbol(Kind::LBrace, "{")?;
        self.keyword(Kind::When, "when")?;
        self.budget = 256;
        let condition = self.expr(1)?;
        self.keyword(Kind::Alert, "alert")?;
        let (chars, _) = self.text()?;
        let template = template(&chars)?;
        self.symbol(Kind::RBrace, "}")?;
        Ok(Rule {
            name: name.into_iter().map(|(c, _)| c).collect(),
            span,
            severity,
            condition,
            template,
        })
    }

    fn spend(&mut self) -> Result<(), Diagnostic> {
        if self.budget == 0 {
            return Err(self.expected(
                "a shorter expression",
                "Split this condition into smaller rules.",
                &[],
            ));
        }
        self.budget -= 1;
        Ok(())
    }

    fn expr(&mut self, minimum: u8) -> Result<Expr, Diagnostic> {
        self.spend()?;
        let span = self.current().span;
        let mut left = match self.current().kind {
            Kind::Not | Kind::Minus => {
                let neg = self.take(Kind::Minus);
                if !neg {
                    if minimum > 3 {
                        return Err(self.expected(
                            "an operand",
                            "Wrap the 'not' expression in parentheses.",
                            &[],
                        ));
                    }
                    self.tokens.next();
                }
                let unary = if neg { UnaryOp::Neg } else { UnaryOp::Not };
                Expr {
                    span,
                    kind: ExprKind::Unary(unary, Box::new(self.expr(if neg { 7 } else { 3 })?)),
                }
            }
            _ => self.primary()?,
        };
        while let Some((op, precedence)) =
            binary(&self.current().kind).filter(|(_, p)| *p >= minimum)
        {
            self.tokens.next();
            let right = self.expr(precedence + 1)?;
            left = Expr {
                span: left.span,
                kind: ExprKind::Binary(op, Box::new(left), Box::new(right)),
            };
            if precedence == 4 && binary(&self.current().kind).is_some_and(|(_, p)| p == 4) {
                return Err(self.expected(
                    "the end of the comparison",
                    "Join separate comparisons with 'and'.",
                    &[],
                ));
            }
        }
        Ok(left)
    }

    fn primary(&mut self) -> Result<Expr, Diagnostic> {
        let span = self.current().span;
        let kind = match self.current().kind {
            Kind::Number(n) => {
                self.tokens.next();
                ExprKind::Number(n)
            }
            Kind::True | Kind::False => {
                let value = self.current().kind == Kind::True;
                self.tokens.next();
                ExprKind::Bool(value)
            }
            Kind::Text(_) => ExprKind::String(self.text()?.0.into_iter().map(|(c, _)| c).collect()),
            Kind::Ident(_) => ExprKind::Field(self.path()?.0),
            Kind::LParen => {
                self.tokens.next();
                let expr = self.expr(1)?;
                self.symbol(Kind::RParen, ")")?;
                return Ok(expr);
            }
            Kind::LBracket => {
                self.tokens.next();
                let mut items = Vec::new();
                if !self.take(Kind::RBracket) {
                    loop {
                        items.push(self.expr(1)?);
                        if !self.take(Kind::Comma) || self.current().kind == Kind::RBracket {
                            break;
                        }
                    }
                    self.symbol(Kind::RBracket, "]")?;
                }
                ExprKind::List(items)
            }
            _ => {
                return Err(self.expected(
                    "an expression",
                    "Use a value, field path, or parenthesized expression.",
                    &["true", "false", "not"],
                ))
            }
        };
        Ok(Expr { kind, span })
    }
}

fn binary(kind: &Kind) -> Option<(BinOp, u8)> {
    use BinOp::*;
    Some(match kind {
        Kind::Or => (Or, 1),
        Kind::And => (And, 2),
        Kind::Eq => (Eq, 4),
        Kind::Ne => (Ne, 4),
        Kind::Lt => (Lt, 4),
        Kind::Le => (Le, 4),
        Kind::Gt => (Gt, 4),
        Kind::Ge => (Ge, 4),
        Kind::Contains => (Contains, 4),
        Kind::In => (In, 4),
        Kind::Plus => (Add, 5),
        Kind::Minus => (Sub, 5),
        Kind::Star => (Mul, 6),
        Kind::Slash => (Div, 6),
        _ => return None,
    })
}

fn template(chars: &[(char, Span)]) -> Result<Vec<TemplatePart>, Diagnostic> {
    let mut chars = chars.iter().copied().peekable();
    let mut parts = Vec::new();
    let mut text = String::new();
    while let Some((c, span)) = chars.next() {
        match c {
            '{' | '}' if chars.next_if(|&(next, _)| next == c).is_some() => text.push(c),
            '{' => {
                if !text.is_empty() {
                    parts.push(TemplatePart::Text(std::mem::take(&mut text)));
                }
                let mut path = String::new();
                while let Some((next, _)) = chars.next_if(|&(next, _)| next != '}') {
                    path.push(next);
                }
                if chars.next().is_none() {
                    return Err(Diagnostic::new(
                        "P002",
                        span,
                        "unclosed template placeholder",
                        "Close the field path with '}', or use '{{' for a literal brace.",
                    ));
                }
                let valid = path.split('.').all(|part| {
                    let mut letters = part.chars();
                    letters.next().is_some_and(ident_start)
                        && letters.all(ident_continue)
                        && keyword(part).is_none()
                });
                if !valid {
                    return Err(Diagnostic::new("P002", span, "invalid template placeholder", "Use a field path such as {account.id}, or double braces for literal braces."));
                }
                parts.push(TemplatePart::Field(path, span));
            }
            '}' => {
                return Err(Diagnostic::new(
                    "P002",
                    span,
                    "unexpected closing brace in alert",
                    "Double the brace ('}}') to display it literally.",
                ))
            }
            _ => text.push(c),
        }
    }
    if !text.is_empty() {
        parts.push(TemplatePart::Text(text));
    }
    Ok(parts)
}

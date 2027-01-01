use crate::diagnostic::{Diagnostic, Span};
use std::collections::{btree_map::Entry, BTreeMap};
use std::fmt::Write;

#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Null,
    Bool(bool),
    Number(String),
    String(String),
    Array(Vec<Value>),
    Object(BTreeMap<String, Value>),
}

impl Value {
    pub fn object<const N: usize>(pairs: [(&str, Self); N]) -> Self {
        Self::Object(
            pairs
                .into_iter()
                .map(|(key, value)| (key.to_owned(), value))
                .collect(),
        )
    }

    pub fn field(&self, path: &str) -> Option<&Self> {
        path.split('.').try_fold(self, |value, key| match value {
            Self::Object(fields) => fields.get(key),
            _ => None,
        })
    }

    pub fn kind(&self) -> &'static str {
        match self {
            Self::Null => "null",
            Self::Bool(_) => "bool",
            Self::Number(_) => "number",
            Self::String(_) => "string",
            Self::Array(_) => "list",
            Self::Object(_) => "object",
        }
    }

    pub fn json(&self, pretty: bool) -> String {
        let mut output = String::new();
        self.write_json(&mut output, pretty, 0);
        output
    }

    fn write_json(&self, output: &mut String, pretty: bool, depth: usize) {
        fn newline(out: &mut String, pretty: bool, depth: usize) {
            if pretty {
                out.push('\n');
                for _ in 0..depth {
                    out.push_str("  ");
                }
            }
        }
        match self {
            Self::Null => output.push_str("null"),
            Self::Number(number) => output.push_str(number),
            Self::Bool(value) => output.push_str(if *value { "true" } else { "false" }),
            Self::String(value) => quote(output, value),
            Self::Array(values) => {
                output.push('[');
                for (index, value) in values.iter().enumerate() {
                    if index > 0 {
                        output.push(',');
                    }
                    newline(output, pretty, depth + 1);
                    value.write_json(output, pretty, depth + 1);
                }
                if !values.is_empty() {
                    newline(output, pretty, depth);
                }
                output.push(']');
            }
            Self::Object(fields) => {
                output.push('{');
                for (index, (key, value)) in fields.iter().enumerate() {
                    if index > 0 {
                        output.push(',');
                    }
                    newline(output, pretty, depth + 1);
                    quote(output, key);
                    output.push(':');
                    if pretty {
                        output.push(' ');
                    }
                    value.write_json(output, pretty, depth + 1);
                }
                if !fields.is_empty() {
                    newline(output, pretty, depth);
                }
                output.push('}');
            }
        }
    }
}

fn quote(out: &mut String, value: &str) {
    out.push('"');
    for c in value.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c < ' ' => write!(out, "\\u{:04x}", u32::from(c)).expect("String is writable"),
            c => out.push(c),
        }
    }
    out.push('"');
}

pub fn json_records(source: &str) -> Result<Vec<Value>, Diagnostic> {
    let mut parser = Json {
        cursor: Cursor::new(source),
    };
    let value = parser.value(0)?;
    parser.whitespace();
    if parser.cursor.peek().is_some() {
        return Err(parser.error("unexpected data after JSON value"));
    }
    let records = match value {
        Value::Object(_) => return Ok(vec![value]),
        Value::Array(values) => values,
        _ => {
            return Err(record_error(
                "expected a JSON object or an array of objects",
            ))
        }
    };
    if let Some(index) = records
        .iter()
        .position(|value| !matches!(value, Value::Object(_)))
    {
        return Err(record_error(&format!(
            "JSON record {index} is not an object"
        )));
    }
    Ok(records)
}

fn record_error(message: &str) -> Diagnostic {
    Diagnostic::new(
        "D002",
        Span {
            line: 1,
            col: 1,
            len: 1,
        },
        message,
        "Supply one object or an array containing only objects.",
    )
}

struct Cursor<'a> {
    rest: &'a str,
    line: usize,
    col: usize,
}

impl<'a> Cursor<'a> {
    fn new(source: &'a str) -> Self {
        Self {
            rest: source,
            line: 1,
            col: 1,
        }
    }
    fn peek(&self) -> Option<char> {
        self.rest.chars().next()
    }
    fn span(&self) -> Span {
        Span {
            line: self.line,
            col: self.col,
            len: 1,
        }
    }
    fn take(&mut self, ch: char) -> bool {
        if self.peek() != Some(ch) {
            return false;
        }
        self.bump();
        true
    }
    fn bump(&mut self) -> Option<char> {
        let c = self.peek()?;
        self.rest = &self.rest[c.len_utf8()..];
        if c == '\n' {
            self.line += 1;
            self.col = 1;
        } else {
            self.col += 1;
        }
        Some(c)
    }
}

struct Json<'a> {
    cursor: Cursor<'a>,
}

impl Json<'_> {
    fn error(&self, message: &str) -> Diagnostic {
        Diagnostic::new(
            "D001",
            self.cursor.span(),
            message,
            "Check JSON delimiters, quoting, and values near this position.",
        )
    }

    fn whitespace(&mut self) {
        while matches!(self.cursor.peek(), Some(' ' | '\t' | '\r' | '\n')) {
            self.cursor.bump();
        }
    }

    fn value(&mut self, depth: usize) -> Result<Value, Diagnostic> {
        self.whitespace();
        if depth > 128 {
            return Err(self.error("JSON nesting exceeds 128 levels"));
        }
        match self.cursor.peek() {
            Some('{') => self.object(depth + 1),
            Some('[') => self.array(depth + 1),
            Some('"') => self.string().map(Value::String),
            Some('n') => self.literal("null", Value::Null),
            Some('t') => self.literal("true", Value::Bool(true)),
            Some('f') => self.literal("false", Value::Bool(false)),
            Some('-' | '0'..='9') => {
                let start = self.cursor.rest;
                if !number(&mut self.cursor) {
                    return Err(self.error("invalid JSON number"));
                }
                Ok(Value::Number(
                    start[..start.len() - self.cursor.rest.len()].to_owned(),
                ))
            }
            _ => Err(self.error("expected a JSON value")),
        }
    }

    fn literal(&mut self, word: &str, value: Value) -> Result<Value, Diagnostic> {
        for ch in word.chars() {
            if !self.cursor.take(ch) {
                return Err(self.error("invalid JSON literal"));
            }
        }
        Ok(value)
    }

    fn object(&mut self, depth: usize) -> Result<Value, Diagnostic> {
        self.cursor.bump();
        self.whitespace();
        let mut fields = BTreeMap::new();
        if !self.cursor.take('}') {
            loop {
                let key = self.string()?;
                self.whitespace();
                if !self.cursor.take(':') {
                    return Err(self.error("expected ':' after object key"));
                }
                let value = self.value(depth)?;
                fields.insert(key, value);
                self.whitespace();
                if self.cursor.take('}') {
                    break;
                }
                if !self.cursor.take(',') {
                    return Err(self.error("expected ',' or '}'"));
                }
                self.whitespace();
            }
        }
        Ok(Value::Object(fields))
    }

    fn array(&mut self, depth: usize) -> Result<Value, Diagnostic> {
        self.cursor.bump();
        self.whitespace();
        let mut values = Vec::new();
        if !self.cursor.take(']') {
            loop {
                values.push(self.value(depth)?);
                self.whitespace();
                if self.cursor.take(']') {
                    break;
                }
                if !self.cursor.take(',') {
                    return Err(self.error("expected ',' or ']'"));
                }
            }
        }
        Ok(Value::Array(values))
    }

    fn string(&mut self) -> Result<String, Diagnostic> {
        if !self.cursor.take('"') {
            return Err(self.error("expected a quoted JSON string"));
        }
        let mut text = String::new();
        loop {
            let escape = match self.cursor.peek() {
                Some('"') => {
                    self.cursor.bump();
                    return Ok(text);
                }
                Some('\\') => {
                    self.cursor.bump();
                    true
                }
                Some(c) if c >= ' ' => {
                    text.push(c);
                    self.cursor.bump();
                    false
                }
                Some(_) => return Err(self.error("unescaped control character in JSON string")),
                None => return Err(self.error("unterminated JSON string")),
            };
            if !escape {
                continue;
            }
            let ch = match self.cursor.peek() {
                Some('"') => '"',
                Some('\\') => '\\',
                Some('/') => '/',
                Some('b') => '\x08',
                Some('f') => '\x0c',
                Some('n') => '\n',
                Some('r') => '\r',
                Some('t') => '\t',
                Some('u') => {
                    self.cursor.bump();
                    text.push(self.unicode()?);
                    continue;
                }
                _ => return Err(self.error("invalid JSON escape")),
            };
            self.cursor.bump();
            text.push(ch);
        }
    }

    fn unicode(&mut self) -> Result<char, Diagnostic> {
        let first = self.hex_word()?;
        let code = if (0xd800..=0xdbff).contains(&first) {
            if !self.cursor.take('\\') || !self.cursor.take('u') {
                return Err(self.error("high surrogate requires a low surrogate"));
            }
            let second = self.hex_word()?;
            if !(0xdc00..=0xdfff).contains(&second) {
                return Err(self.error("expected a low surrogate"));
            }
            0x10000 + ((first - 0xd800) << 10) + (second - 0xdc00)
        } else {
            first
        };
        char::from_u32(code).ok_or_else(|| self.error("invalid Unicode scalar in JSON string"))
    }

    fn hex_word(&mut self) -> Result<u32, Diagnostic> {
        let mut value = 0;
        for _ in 0..4 {
            let digit = self
                .cursor
                .peek()
                .and_then(|c| c.to_digit(16))
                .ok_or_else(|| self.error("expected four hexadecimal escape digits"))?;
            self.cursor.bump();
            value = (value << 4) | digit;
        }
        Ok(value)
    }
}

fn number(cursor: &mut Cursor<'_>) -> bool {
    fn digits(cursor: &mut Cursor<'_>) -> bool {
        let started = cursor.rest.len();
        while matches!(cursor.peek(), Some('0'..='9')) {
            cursor.bump();
        }
        started != cursor.rest.len()
    }

    cursor.take('-');
    if cursor.take('0') {
        if matches!(cursor.peek(), Some('0'..='9')) {
            return false;
        }
    } else if !digits(cursor) {
        return false;
    }
    if cursor.take('.') && !digits(cursor) {
        return false;
    }
    if cursor.take('e') || cursor.take('E') {
        if !cursor.take('+') {
            cursor.take('-');
        }
        if !digits(cursor) {
            return false;
        }
    }
    true
}

pub fn csv_records(source: &str) -> Result<Vec<Value>, Diagnostic> {
    let mut cursor = Cursor::new(source);
    if cursor.peek().is_none() {
        return Ok(Vec::new());
    }
    let mut fields = BTreeMap::new();
    let headers = row(&mut cursor)?;
    for (header, span) in &headers {
        if header.split('.').any(str::is_empty) || header.split('.').count() > 128 {
            return Err(csv_error(
                *span,
                "invalid CSV header path",
                "Use nonempty dot-separated segments (up to 128).",
            ));
        }
        if !insert(&mut fields, header, Value::Null) {
            return Err(csv_error(
                *span,
                "duplicate or conflicting CSV header path",
                "Give each column a unique path; a path cannot also be a parent of another column.",
            ));
        }
    }
    let mut records = Vec::new();
    while cursor.peek().is_some() {
        let start = cursor.span();
        let cells = row(&mut cursor)?;
        if cells.len() != headers.len() {
            return Err(csv_error(
                start,
                "CSV row has a different number of fields than the header",
                "Supply exactly one cell per header column.",
            ));
        }
        let mut fields = BTreeMap::new();
        for ((header, _), (cell, _)) in headers.iter().zip(cells) {
            let value = match cell.as_str() {
                "true" => Value::Bool(true),
                "false" => Value::Bool(false),
                _ => {
                    let mut cursor = Cursor::new(&cell);
                    if number(&mut cursor) && cursor.rest.is_empty() {
                        Value::Number(cell)
                    } else {
                        Value::String(cell)
                    }
                }
            };
            insert(&mut fields, header, value);
        }
        records.push(Value::Object(fields));
    }
    Ok(records)
}

fn csv_error(span: Span, message: &str, suggestion: &str) -> Diagnostic {
    Diagnostic::new("D003", span, message, suggestion)
}

fn row(cursor: &mut Cursor<'_>) -> Result<Vec<(String, Span)>, Diagnostic> {
    let mut cells = Vec::new();
    loop {
        let span = cursor.span();
        let mut cell = String::new();
        if cursor.take('"') {
            loop {
                match cursor.bump() {
                    Some('"') if cursor.take('"') => cell.push('"'),
                    Some('"') => break,
                    Some(c) => cell.push(c),
                    None => {
                        return Err(csv_error(
                            span,
                            "unterminated quoted CSV field",
                            "Close the field with a double quote.",
                        ))
                    }
                }
            }
        } else {
            while let Some(c) = cursor
                .peek()
                .filter(|&c| !matches!(c, ',' | '\r' | '\n' | '"'))
            {
                cursor.bump();
                cell.push(c);
            }
        }
        cells.push((cell, span));
        if cursor.take(',') {
            continue;
        }
        if cursor.peek().is_none() || cursor.take('\n') || (cursor.take('\r') && cursor.take('\n'))
        {
            return Ok(cells);
        }
        return Err(csv_error(cursor.span(), "unexpected character after CSV field", "Separate fields with commas and quote fields containing quotes or newlines; double internal quotes."));
    }
}

fn insert(fields: &mut BTreeMap<String, Value>, path: &str, value: Value) -> bool {
    if let Some((head, rest)) = path.split_once('.') {
        let parent = fields
            .entry(head.to_owned())
            .or_insert_with(|| Value::Object(BTreeMap::new()));
        if let Value::Object(fields) = parent {
            insert(fields, rest, value)
        } else {
            false
        }
    } else if let Entry::Vacant(entry) = fields.entry(path.to_owned()) {
        entry.insert(value);
        true
    } else {
        false
    }
}

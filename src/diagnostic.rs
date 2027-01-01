use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Span {
    pub line: usize,
    pub col: usize,
    pub len: usize,
}

#[derive(Debug)]
pub struct Diagnostic {
    pub code: &'static str,
    pub message: String,
    pub span: Span,
    pub suggestion: String,
}

impl Diagnostic {
    pub fn new(
        code: &'static str,
        span: Span,
        message: impl Into<String>,
        suggestion: impl Into<String>,
    ) -> Self {
        Self {
            code,
            message: message.into(),
            span,
            suggestion: suggestion.into(),
        }
    }

    pub fn render(&self, source: &str) -> String {
        let line = source
            .split('\n')
            .nth(self.span.line.saturating_sub(1))
            .unwrap_or("")
            .trim_end_matches('\r');
        let indent: String = line
            .chars()
            .take(self.span.col.saturating_sub(1))
            .map(|c| if c == '\t' { c } else { ' ' })
            .collect();
        let pad = self
            .span
            .col
            .saturating_sub(1)
            .saturating_sub(indent.chars().count());
        let width = line
            .chars()
            .count()
            .saturating_sub(self.span.col.saturating_sub(1));
        format!(
            "{self}\n  | {line}\n  | {indent}{}{}\n  = help: {}",
            " ".repeat(pad),
            "^".repeat(self.span.len.min(width).max(1)),
            self.suggestion
        )
    }
}

impl fmt::Display for Diagnostic {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "error[{}] at {}:{}: {}",
            self.code, self.span.line, self.span.col, self.message
        )
    }
}

pub fn closest<'a>(word: &str, options: impl IntoIterator<Item = &'a str>) -> Option<&'a str> {
    options
        .into_iter()
        .map(|option| {
            let mut row: Vec<_> = (0..=option.chars().count()).collect();
            for (i, left) in word.chars().enumerate() {
                let mut diagonal = row[0];
                row[0] = i + 1;
                for (j, right) in option.chars().enumerate() {
                    let old = row[j + 1];
                    row[j + 1] = (diagonal + usize::from(left != right))
                        .min(old + 1)
                        .min(row[j] + 1);
                    diagonal = old;
                }
            }
            (row[row.len() - 1], option)
        })
        .filter(|(distance, _)| *distance <= 2)
        .min()
        .map(|(_, option)| option)
}

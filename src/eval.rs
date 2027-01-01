use crate::ast::*;
use crate::data::Value;
use crate::diagnostic::{Diagnostic, Span};
use std::borrow::Cow;
use std::cmp::Ordering;

pub fn evaluate(program: &Program, records: &[Value]) -> Result<Value, Diagnostic> {
    let mut alerts = Vec::new();
    for (index, record) in records.iter().enumerate() {
        evaluate_record(program, record, index, &mut alerts).map_err(|mut diagnostic| {
            diagnostic.message = format!("record {index}: {}", diagnostic.message);
            diagnostic
        })?;
    }
    Ok(Value::object([
        (
            "summary",
            Value::object([
                ("records_evaluated", count(records.len())),
                ("rules_evaluated", count(program.rules.len())),
                ("alerts_triggered", count(alerts.len())),
            ]),
        ),
        ("alerts", Value::Array(alerts)),
    ]))
}

fn count(n: usize) -> Value {
    Value::Number(n.to_string())
}

fn evaluate_record(
    program: &Program,
    record: &Value,
    index: usize,
    alerts: &mut Vec<Value>,
) -> Result<(), Diagnostic> {
    if let Some(schema) = &program.schema {
        for declaration in &schema.fields {
            let value = field(record, &declaration.path, declaration.span)?;
            let expected = match declaration.ty {
                Type::Number => "number",
                Type::String => "string",
                Type::Bool => "bool",
                Type::Any => continue,
            };
            if expected != value.kind() {
                return Err(wrong_type(value, expected, declaration.span));
            }
        }
    }
    for rule in &program.rules {
        let result = expr(&rule.condition, record)?;
        if boolean(&result, rule.condition.span)? {
            let mut message = String::new();
            for part in &rule.template {
                match part {
                    TemplatePart::Text(text) => message.push_str(text),
                    TemplatePart::Field(path, span) => {
                        let value = field(record, path, *span)?;
                        match value {
                            Value::String(text) => message.push_str(text),
                            _ => message.push_str(&value.json(false)),
                        }
                    }
                }
            }
            alerts.push(Value::object([
                ("rule", Value::String(rule.name.clone())),
                ("severity", Value::String(rule.severity.as_str().into())),
                ("message", Value::String(message)),
                ("record_index", count(index)),
            ]));
        }
    }
    Ok(())
}

fn field<'a>(record: &'a Value, path: &str, span: Span) -> Result<&'a Value, Diagnostic> {
    record.field(path).ok_or_else(|| {
        Diagnostic::new(
            "R001",
            span,
            format!("missing field '{path}'"),
            "Add this field to the record or correct the path in the rule.",
        )
    })
}

fn wrong_type(value: &Value, expected: &str, span: Span) -> Diagnostic {
    Diagnostic::new(
        "R002",
        span,
        format!("expected {expected}, found {}", value.kind()),
        format!("Provide a value of type {expected} in the input data or adjust the rule."),
    )
}

fn boolean(value: &Value, span: Span) -> Result<bool, Diagnostic> {
    if let Value::Bool(flag) = value {
        Ok(*flag)
    } else {
        Err(wrong_type(value, "bool", span))
    }
}

fn string(value: &Value, span: Span) -> Result<&str, Diagnostic> {
    if let Value::String(text) = value {
        Ok(text)
    } else {
        Err(wrong_type(value, "string", span))
    }
}

fn numeric(value: &Value, span: Span) -> Result<f64, Diagnostic> {
    let Value::Number(raw) = value else {
        return Err(wrong_type(value, "number", span));
    };
    raw.parse::<f64>()
        .ok()
        .filter(|n| n.is_finite())
        .ok_or_else(|| {
            Diagnostic::new(
                "R003",
                span,
                "number cannot be represented as a finite arithmetic value",
                "Use a smaller finite number.",
            )
        })
}

fn expr<'a>(node: &Expr, record: &'a Value) -> Result<Cow<'a, Value>, Diagnostic> {
    let value = match &node.kind {
        ExprKind::Number(n) => Value::Number(n.to_string()),
        ExprKind::String(text) => Value::String(text.clone()),
        ExprKind::Bool(flag) => Value::Bool(*flag),
        ExprKind::Field(path) => return field(record, path, node.span).map(Cow::Borrowed),
        ExprKind::List(items) => Value::Array(
            items
                .iter()
                .map(|item| expr(item, record).map(Cow::into_owned))
                .collect::<Result<_, _>>()?,
        ),
        ExprKind::Unary(op, value) => {
            let evaluated = expr(value, record)?;
            match op {
                UnaryOp::Not => Value::Bool(!boolean(&evaluated, value.span)?),
                UnaryOp::Neg => Value::Number((-numeric(&evaluated, value.span)?).to_string()),
            }
        }
        ExprKind::Binary(op, left, right) => binary(*op, left, right, record)?,
    };
    Ok(Cow::Owned(value))
}

fn binary(op: BinOp, left: &Expr, right: &Expr, record: &Value) -> Result<Value, Diagnostic> {
    use BinOp::*;
    let lhs = expr(left, record)?;
    if matches!(op, And | Or) {
        let flag = boolean(&lhs, left.span)?;
        if (op == And && !flag) || (op == Or && flag) {
            return Ok(Value::Bool(flag));
        }
        let rhs = expr(right, record)?;
        return Ok(Value::Bool(boolean(&rhs, right.span)?));
    }
    let rhs = expr(right, record)?;
    Ok(match op {
        And | Or => unreachable!("evaluated above"),
        Add | Sub | Mul | Div => {
            let a = numeric(&lhs, left.span)?;
            let b = numeric(&rhs, right.span)?;
            let result = match op {
                Add => a + b,
                Sub => a - b,
                Mul => a * b,
                Div => a / b,
                _ => unreachable!(),
            };
            if !result.is_finite() {
                let message = if op == Div && b == 0.0 {
                    "division by zero"
                } else {
                    "arithmetic result is not finite"
                };
                return Err(Diagnostic::new(
                    "R003",
                    right.span,
                    message,
                    "Use finite, smaller operands and a nonzero divisor.",
                ));
            }
            Value::Number(result.to_string())
        }
        Contains => Value::Bool(string(&lhs, left.span)?.contains(string(&rhs, right.span)?)),
        In => {
            if !matches!(*lhs, Value::Number(_) | Value::String(_) | Value::Bool(_)) {
                return Err(wrong_type(
                    &lhs,
                    "a scalar (number, string, or bool)",
                    left.span,
                ));
            }
            let Value::Array(items) = &*rhs else {
                return Err(wrong_type(&rhs, "list", right.span));
            };
            let mut found = false;
            for item in items {
                found |= compare(&lhs, item, left.span, right.span, true)? == Ordering::Equal;
            }
            Value::Bool(found)
        }
        Eq | Ne | Lt | Le | Gt | Ge => {
            let order = compare(&lhs, &rhs, left.span, right.span, matches!(op, Eq | Ne))?;
            Value::Bool(match op {
                Eq => order.is_eq(),
                Ne => !order.is_eq(),
                Lt => order.is_lt(),
                Le => !order.is_gt(),
                Gt => order.is_gt(),
                Ge => !order.is_lt(),
                _ => unreachable!(),
            })
        }
    })
}

fn compare(
    a: &Value,
    b: &Value,
    left: Span,
    right: Span,
    allow_bool: bool,
) -> Result<Ordering, Diagnostic> {
    match (a, b) {
        (Value::Number(_), Value::Number(_)) => Ok(numeric(a, left)?
            .partial_cmp(&numeric(b, right)?)
            .expect("finite operands")),
        (Value::String(a), Value::String(b)) => Ok(a.cmp(b)),
        (Value::Bool(a), Value::Bool(b)) if allow_bool => Ok(a.cmp(b)),
        (Value::Number(_) | Value::String(_), _) => Err(wrong_type(b, a.kind(), right)),
        (Value::Bool(_), _) if allow_bool => Err(wrong_type(b, "bool", right)),
        _ => Err(wrong_type(
            a,
            if allow_bool {
                "number, string, or bool"
            } else {
                "number or string"
            },
            left,
        )),
    }
}

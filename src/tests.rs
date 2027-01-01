use crate::ast::{BinOp, ExprKind, UnaryOp};
use crate::data::{csv_records, json_records, Value};
use crate::diagnostic::Diagnostic;
use crate::lexer::{lex, Kind};
use crate::{eval, parser, typecheck};

fn rule(condition: &str, template: &str) -> String {
    format!("rule \"sample\" severity low {{\n  when {condition}\n  alert \"{template}\"\n}}")
}

fn run(source: &str, input: &str) -> Result<Value, Diagnostic> {
    let program = parser::parse(source)?;
    typecheck::check(&program)?;
    eval::evaluate(&program, &json_records(input)?)
}

#[test]
fn lexer_tracks_unicode_columns_and_escaped_strings() {
    let tokens = lex("# ignored\r\n\"é\\n\" <= 1.25 != 2").unwrap();
    assert_eq!(
        (tokens[0].span.line, tokens[0].span.col, tokens[0].span.len),
        (2, 1, 5)
    );
    let Kind::Text(chars) = &tokens[0].kind else {
        panic!("expected a string");
    };
    assert_eq!((chars[1].0, chars[1].1.col), ('\n', 3));
    assert_eq!(tokens[1].kind, Kind::Le);
    assert_eq!(tokens[1].span.col, 7);
    assert_eq!(tokens[2].kind, Kind::Number(1.25));
    assert_eq!(tokens[3].kind, Kind::Ne);
    assert_eq!(lex("").unwrap()[0].kind, Kind::End);

    let source = "rule \"broken\n";
    let error = lex(source).unwrap_err();
    assert_eq!(error.code, "L002");
    assert_eq!(error.span.col, 6);
    let rendering = error.render(source);
    assert!(rendering.contains("at 1:6"));
    assert!(rendering.contains("     ^"));
    assert!(rendering.contains("Close the string"));
}

#[test]
fn parser_builds_precedence_and_accepts_empty_programs() {
    let source = rule(
        "false or true and not not 1 + 2 * -3 >= 10",
        "{{ok}} {item.id}",
    );
    let program = parser::parse(&source).unwrap();
    let ExprKind::Binary(BinOp::Or, _, right) = &program.rules[0].condition.kind else {
        panic!("or");
    };
    let ExprKind::Binary(BinOp::And, _, right) = &right.kind else {
        panic!("and");
    };
    let ExprKind::Unary(UnaryOp::Not, right) = &right.kind else {
        panic!("not");
    };
    let ExprKind::Unary(UnaryOp::Not, right) = &right.kind else {
        panic!("second not");
    };
    let ExprKind::Binary(BinOp::Ge, left, _) = &right.kind else {
        panic!("comparison");
    };
    let ExprKind::Binary(BinOp::Add, _, right) = &left.kind else {
        panic!("addition");
    };
    let ExprKind::Binary(BinOp::Mul, _, right) = &right.kind else {
        panic!("multiplication");
    };
    assert!(matches!(right.kind, ExprKind::Unary(UnaryOp::Neg, _)));
    assert!(parser::parse("").unwrap().rules.is_empty());
    assert!(parser::parse("schema {}")
        .unwrap()
        .schema
        .unwrap()
        .fields
        .is_empty());
    assert!(parser::parse(&rule("1 < 2 < 3", "")).is_err());
}

#[test]
fn parser_diagnostics_suggest_exact_repairs() {
    let source = "rule \"sample\" severity hgh {}";
    let error = parser::parse(source).unwrap_err();
    assert_eq!((error.span.line, error.span.col), (1, 24));
    assert_eq!(error.suggestion, "Did you mean 'high'?");
    let missing_brace = rule("true", "");
    assert_eq!(
        parser::parse(missing_brace.trim_end_matches('}'))
            .unwrap_err()
            .suggestion,
        "Add '}' here."
    );
    assert_eq!(
        parser::parse(&rule("true", "{item.id")).unwrap_err().code,
        "P002"
    );
    assert_eq!(
        parser::parse(&rule("true", "{bad path}")).unwrap_err().code,
        "P002"
    );
    assert_eq!(
        parser::parse(&rule("true", "{item.rule}"))
            .unwrap_err()
            .code,
        "P002"
    );
    assert!(parser::parse(&rule(&"(".repeat(300), "")).is_err());
}

#[test]
fn checker_enforces_schemas_and_infers_undeclared_inputs() {
    let source = format!(
        "schema {{ item.cost: number }}\n{}",
        rule("item.cst > 0", "")
    );
    let error = typecheck::check(&parser::parse(&source).unwrap()).unwrap_err();
    assert_eq!(
        (error.code, error.span.line, error.span.col),
        ("T003", 3, 8)
    );
    assert_eq!(error.suggestion, "Did you mean 'item.cost'?");
    let source = format!(
        "schema {{ item.cost: number }}\n{}",
        rule("true", "é {item.cst}")
    );
    let error = typecheck::check(&parser::parse(&source).unwrap()).unwrap_err();
    assert_eq!(
        (error.code, error.span.line, error.span.col),
        ("T003", 4, 12)
    );
    for invalid in [
        "1",
        "true + 1 > 0",
        "1 and true",
        "1 == \"1\"",
        "true < false",
        "1 contains \"1\"",
        "1 in 2",
        "1 in [1, \"a\"]",
        "x == y and x > 1 and y contains \"a\"",
    ] {
        let parsed = parser::parse(&rule(invalid, "")).unwrap();
        assert_eq!(
            typecheck::check(&parsed).unwrap_err().code,
            "T004",
            "{invalid}"
        );
    }
    for valid in [
        "x > 1",
        "x == y and y > 1",
        "x in values",
        "x in []",
        "not false",
    ] {
        typecheck::check(&parser::parse(&rule(valid, "{untyped.id}")).unwrap()).unwrap();
    }
    let valid = rule("true", "");
    let repeated = parser::parse(&format!("{valid}\n{valid}")).unwrap();
    assert_eq!(typecheck::check(&repeated).unwrap_err().code, "T002");
    let duplicate = parser::parse("schema { item: number, item: string }").unwrap();
    assert_eq!(typecheck::check(&duplicate).unwrap_err().code, "T001");
}

#[test]
fn json_accepts_nested_unicode_and_exponents_and_rejects_bad_syntax() {
    let input = r#"{"obj":{"astral":"\uD83D\uDE80","escaped":"\b\f\n\t\u0000"},"num":-1.2e+310,"v":[null,true]}"#;
    let records = json_records(input).unwrap();
    let value = &records[0];
    assert_eq!(value.field("obj.astral"), Some(&Value::String("🚀".into())));
    assert_eq!(value.field("num"), Some(&Value::Number("-1.2e+310".into())));
    for pretty in [false, true] {
        assert_eq!(json_records(&value.json(pretty)).unwrap(), records);
    }
    assert!(json_records("[]").unwrap().is_empty());
    assert_eq!(json_records("{}").unwrap().len(), 1);
    for input in [
        "[1]",
        "null",
        r#"{"a":01}"#,
        r#"{"a":1.}"#,
        r#"{"a":1e+}"#,
        r#"{"a":"\uD800"}"#,
        r#"{"a":"\uDC00"}"#,
        r#"{"a":"\q"}"#,
        r#"{"a":1,}"#,
        "[] true",
        "{\"a\":\"bad\nstring\"}",
        "[{},]",
    ] {
        assert!(json_records(input).is_err(), "{input}");
    }
}

#[test]
fn csv_handles_quoted_multiline_cells_and_rejects_malformed_rows() {
    let records =
        csv_records("x.label,x.count,x.ok,x.empty\r\n\"a,\"\"b\"\"\r\nc\",-2.5,true,\r\n").unwrap();
    let value = &records[0];
    assert_eq!(
        value.field("x.label"),
        Some(&Value::String("a,\"b\"\r\nc".into()))
    );
    assert_eq!(value.field("x.count"), Some(&Value::Number("-2.5".into())));
    assert_eq!(value.field("x.ok"), Some(&Value::Bool(true)));
    assert_eq!(value.field("x.empty"), Some(&Value::String(String::new())));
    assert!(csv_records("").unwrap().is_empty());
    assert!(csv_records("name\n").unwrap().is_empty());
    for source in [
        "x,x\n",
        "a,a.b\n",
        "a.b,a\n",
        "a..x\n",
        "a,b\n1\n",
        "a\n\"bad",
        "a\nbad\"",
        "x\r",
        "a\n\"a\" b",
    ] {
        assert_eq!(csv_records(source).unwrap_err().code, "D003", "{source}");
    }
    let error = csv_records("x,y\n1,2\n3").unwrap_err();
    assert_eq!((error.span.line, error.span.col), (3, 1));
}

#[test]
fn evaluation_is_ordered_short_circuits_and_interpolates() {
    let first = rule(
        "false and missing or amount * 2 >= 10 and flag in [true]",
        "{{{name}}} {amount}",
    );
    let second = rule("name contains \"A\"", "also {name}").replace("\"sample\"", "\"second\"");
    let source = format!("{first}\n{second}");
    let input = r#"[{"name":"Ada","amount":5,"flag":true},{"name":"Alex","amount":6,"flag":true}]"#;
    let output = run(&source, input).unwrap().json(false);
    assert_eq!(output, run(&source, input).unwrap().json(false));
    assert_eq!(
        output,
        concat!(
            r#"{"alerts":[{"message":"{Ada} 5","record_index":0,"rule":"sample","severity":"low"},"#,
            r#"{"message":"also Ada","record_index":0,"rule":"second","severity":"low"},"#,
            r#"{"message":"{Alex} 6","record_index":1,"rule":"sample","severity":"low"},"#,
            r#"{"message":"also Alex","record_index":1,"rule":"second","severity":"low"}],"#,
            r#""summary":{"alerts_triggered":4,"records_evaluated":2,"rules_evaluated":2}}"#
        )
    );
    let empty = run(&source, "[]").unwrap();
    assert_eq!(empty.field("alerts"), Some(&Value::Array(vec![])));
    assert_eq!(
        run("", "{}").unwrap().field("summary.rules_evaluated"),
        Some(&Value::Number("0".into()))
    );
    assert_eq!(
        run(&rule("x in items", ""), r#"{"x":2,"items":[1,2.0,3]}"#)
            .unwrap()
            .field("summary.alerts_triggered"),
        Some(&Value::Number("1".into()))
    );
}

#[test]
fn evaluation_reports_bad_records_without_partial_output() {
    for (source, input, code) in [
        (rule("amount > 0", ""), "[{\"amount\":1},{}]", "R001"),
        (rule("amount > 0", ""), r#"{"amount":"5"}"#, "R002"),
        (rule("1 / amount >= 0", ""), r#"{"amount":0}"#, "R003"),
        (rule("amount >= 0", ""), r#"{"amount":1e400}"#, "R003"),
        (rule("true", "{name}"), "{}", "R001"),
        (
            format!("schema {{ amount: number }}\n{}", rule("false", "")),
            r#"{"amount":"5"}"#,
            "R002",
        ),
    ] {
        let error = run(&source, input).unwrap_err();
        assert_eq!(error.code, code);
        assert!(error.message.starts_with("record "));
    }
}

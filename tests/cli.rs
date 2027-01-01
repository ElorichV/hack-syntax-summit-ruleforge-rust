use std::process::{Command, Output};

fn cli(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_ruleforge"))
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .args(args)
        .output()
        .unwrap()
}

fn text(output: Vec<u8>) -> String {
    String::from_utf8(output).unwrap()
}

#[test]
fn all_five_examples_check_and_emit_the_expected_alert() {
    for (rules, input, alert, records, severity) in [
        (
            "01_negative_balance.rf",
            "01_accounts.json",
            "Saldo negativo en AC-104",
            3,
            "high",
        ),
        (
            "02_fraud_velocity.rf",
            "02_transactions.json",
            "Review transaction TX-9: 7 attempts in 10 minutes",
            2,
            "critical",
        ),
        (
            "03_sla_breach_ops.rf",
            "03_incidents.csv",
            "Incident INC-71 exceeded its 60-minute SLA",
            3,
            "high",
        ),
        (
            "04_kyc_compliance.rf",
            "04_customers.json",
            "KYC documents missing for C-11 (EU)",
            2,
            "medium",
        ),
        (
            "05_inventory_reorder.rf",
            "05_inventory.csv",
            "Reorder SKU-RED: 18 in stock, 8 reserved",
            2,
            "low",
        ),
    ] {
        let rules = format!("examples/{rules}");
        let input = format!("examples/{input}");
        let checked = cli(&["check", &rules]);
        assert!(checked.status.success(), "{}", text(checked.stderr));
        assert_eq!(text(checked.stdout), "OK: 1 rule(s) checked\n");
        let result = cli(&["run", &rules, "--data", &input, "--pretty"]);
        assert!(result.status.success(), "{}", text(result.stderr));
        let output = text(result.stdout);
        for expected in [
            format!(r#""message": "{alert}""#),
            format!(r#""severity": "{severity}""#),
            format!(r#""records_evaluated": {records}"#),
            r#""rules_evaluated": 1"#.to_owned(),
            r#""record_index": 0"#.to_owned(),
            r#""alerts_triggered": 1"#.to_owned(),
        ] {
            assert!(output.contains(&expected), "{output}");
        }
    }
}

#[test]
fn cli_supports_metadata_ast_compact_output_and_failures() {
    assert!(text(cli(&["--help"]).stdout).contains("ruleforge ast"));
    assert_eq!(
        text(cli(&["--version"]).stdout),
        concat!("ruleforge ", env!("CARGO_PKG_VERSION"), "\n")
    );
    let rules = "examples/01_negative_balance.rf";
    let ast = cli(&["ast", rules]);
    assert!(ast.status.success());
    assert!(text(ast.stdout).contains("saldo_negativo"));
    let output = cli(&["run", rules, "--data", "examples/01_accounts.json"]);
    assert!(output.status.success());
    assert_eq!(text(output.stdout).lines().count(), 1);
    let missing = cli(&["run", rules]);
    assert!(!missing.status.success());
    assert!(missing.stdout.is_empty());
    assert!(text(missing.stderr).contains("Invalid arguments"));
    let wrong_data = cli(&["run", rules, "--data", "examples/01_negative_balance.rf"]);
    assert!(!wrong_data.status.success());
    assert!(wrong_data.stdout.is_empty());
    assert!(text(wrong_data.stderr).contains("expected a .json or .csv data file"));
    let malformed = cli(&["check", "examples/01_accounts.json"]);
    assert!(!malformed.status.success());
    assert!(malformed.stdout.is_empty());
    let diagnostic = text(malformed.stderr);
    assert!(diagnostic.contains("examples/01_accounts.json: error[P001] at 1:1"));
    assert!(diagnostic.contains("help: Start a new rule"));
}

use ruleforge::{data, eval, parser, typecheck};
use std::env;
use std::fs;
use std::path::Path;
use std::process::ExitCode;

const HELP: &str = "RuleForge — declarative data validation and alerts

Usage:
  ruleforge check <rules.rf>
  ruleforge run <rules.rf> --data <file.json|file.csv> [--pretty]
  ruleforge ast <rules.rf>
  ruleforge --help
  ruleforge --version";

fn main() -> ExitCode {
    match command(&env::args().skip(1).collect::<Vec<_>>()) {
        Ok(output) => {
            println!("{output}");
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("{error}");
            ExitCode::from(1)
        }
    }
}

fn read(path: &str) -> Result<String, String> {
    fs::read_to_string(path).map_err(|error| format!("{path}: {error}"))
}

fn command(args: &[String]) -> Result<String, String> {
    let parts: Vec<_> = args.iter().map(String::as_str).collect();
    let (mode, rules, data_file, pretty) = match parts.as_slice() {
        ["--help" | "-h"] => return Ok(HELP.to_owned()),
        ["--version" | "-V"] => return Ok(format!("ruleforge {}", env!("CARGO_PKG_VERSION"))),
        [mode @ ("check" | "ast"), rules] => (*mode, *rules, None, false),
        ["run", rules, "--data", data] => ("run", *rules, Some(*data), false),
        ["run", rules, "--data", data, "--pretty"] => ("run", *rules, Some(*data), true),
        _ => return Err(format!("Invalid arguments.\n\n{HELP}")),
    };
    let source = read(rules)?;
    let report =
        |error: ruleforge::diagnostic::Diagnostic| format!("{rules}: {}", error.render(&source));
    let program = parser::parse(&source).map_err(report)?;
    typecheck::check(&program).map_err(report)?;
    if let Some(path) = data_file {
        let parse = match Path::new(path).extension().and_then(|ext| ext.to_str()) {
            Some("json") => data::json_records,
            Some("csv") => data::csv_records,
            _ => return Err(format!("{path}: expected a .json or .csv data file")),
        };
        let input = read(path)?;
        let records = parse(&input).map_err(|error| format!("{path}: {}", error.render(&input)))?;
        return Ok(eval::evaluate(&program, &records)
            .map_err(report)?
            .json(pretty));
    }
    if mode == "ast" {
        Ok(format!("{program:#?}"))
    } else {
        Ok(format!("OK: {} rule(s) checked", program.rules.len()))
    }
}

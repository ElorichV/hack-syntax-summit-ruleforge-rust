# RuleForge DSL

RuleForge is a dependency-free Rust CLI that turns readable validation and monitoring rules into structured alerts. Validate rules before running them, then evaluate them on nested JSON records or CSV rows. Rules never modify input.

**Syntax Summit 2027 · DSL track** · [Language design](docs/LANGUAGE_DESIGN.md) · [Submission and demo script](SUBMISSION.md)

## Quickstart

Install a stable Rust toolchain with Cargo, then run from the repository root:

```sh
cargo build --release
./target/release/ruleforge check examples/01_negative_balance.rf
./target/release/ruleforge run examples/01_negative_balance.rf --data examples/01_accounts.json --pretty
```

The demo emits one high-severity alert: `Saldo negativo en AC-104`. JSON output has a `summary` (records, distinct rules and alerts) and an `alerts` array with rule name, severity, message and zero-based record index. The default output is compact; `--pretty` indents it. A match is a successful run, not a process error.

## CLI

```text
ruleforge check <rules.rf>
ruleforge run <rules.rf> --data <file.json|file.csv> [--pretty]
ruleforge ast <rules.rf>
ruleforge --help
ruleforge --version
```

`check` lexes, parses and type-checks without input data. `run` performs the same preflight before reading records. `ast` shows the checked tree in a human-readable debug format. Errors go to stderr with a nonzero status; source diagnostics include line, column, caret, and a suggested fix.

## Grammar at a glance

```ebnf
program = [ schema ], { rule } ;
schema  = "schema", "{", [ field, { ",", field }, [ "," ] ], "}" ;
field   = path, ":", ( "number" | "string" | "bool" | "any" ) ;
rule    = "rule", string, "severity", level, "{",
          "when", expression, "alert", template, "}" ;
level   = "low" | "medium" | "high" | "critical" ;
path    = identifier, { ".", identifier } ;
```

Precedence (low to high): `or`, `and`, `not`, comparisons / `in` / `contains`, `+` / `-`, `*` / `/`, unary `-`. Use `{field.path}` in alert text, and double braces for literal braces. The [full grammar](docs/LANGUAGE_DESIGN.md) explains the type checker and data formats.

## Examples

Use each pair as `ruleforge run examples/<rule> --data examples/<data> --pretty`.

| Rule | Data | Trigger |
| --- | --- | --- |
| `01_negative_balance.rf` | `01_accounts.json` | A debit account goes below zero |
| `02_fraud_velocity.rf` | `02_transactions.json` | Rapid attempts plus a large amount or monitored channel |
| `03_sla_breach_ops.rf` | `03_incidents.csv` | An unresolved incident exceeds its SLA |
| `04_kyc_compliance.rf` | `04_customers.json` | A customer in a monitored region is missing documents |
| `05_inventory_reorder.rf` | `05_inventory.csv` | Available stock will not cover demand during lead time |

JSON accepts one object or an array of objects. CSV's dotted headers nest values (for example `incident.resolved`); CSV booleans are `true` and `false`.

```sh
cargo test
cargo clippy --all-targets -- -D warnings
cargo build --release
```

[MIT license](LICENSE).

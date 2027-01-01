# RuleForge DSL — Syntax Summit 2027

**Track:** DSL · **Deadline:** January 14, 2027 · **Platform:** [Devpost](https://syntax-summit.devpost.com/)

## What it solves

Teams often encode validation and alert thresholds in scripts, spreadsheets, or dashboards. That makes the rules hard to review and reuse. RuleForge gives analysts and engineers a small, readable language for reviewing rules before evaluating them on operational or financial records. All examples run locally with synthetic data.

## Rubric

| Criterion | Points | Evidence |
| --- | ---: | --- |
| Innovation | 25 | The same inspectable rule format covers transaction velocity, compliance, SLA and inventory examples across JSON and CSV. A named rule stays traceable from source to emitted alert. |
| Technical Implementation | 25 | Zero-dependency Rust pipeline: lexer → AST → static checker → record evaluator → JSON. Tests cover malformed data, diagnostics, deterministic output and all five demos. |
| Language Design | 20 | The optional schema, expression precedence, closed-path validation and interpolation are documented in [the EBNF and language design](docs/LANGUAGE_DESIGN.md). Errors include a source pointer and a fix. |

## Demo script — 2:40

| Time | Show and say |
| --- | --- |
| 0:00–0:25 | “When policy is hidden inside scripts, changing a threshold is hard to review. Here's one readable rule for overdrawn debit accounts.” Show the exact rule in `01_negative_balance.rf`. |
| 0:25–0:55 | Run `ruleforge check examples/01_negative_balance.rf`. In a **copy** of the rule, change `account.balance` to `account.balnce` and run `check` on the copy. Point out line, column, caret and suggested path. |
| 0:55–1:30 | Run `ruleforge run examples/01_negative_balance.rf --data examples/01_accounts.json --pretty`. Show the linked rule name, message and record index; explain why positive and credit balances did not match. |
| 1:30–2:05 | Run `ruleforge run examples/03_sla_breach_ops.rf --data examples/03_incidents.csv --pretty`. Show how a CSV header creates an incident path, and contrast a breach with a resolved incident. |
| 2:05–2:40 | Show the grammar and five examples. “One binary, no service or dependencies. Check before running, and send the JSON output wherever your team needs it.” |

Before recording, run `cargo build --release` and add `target/release` to PATH, or invoke the binary by its explicit path. No video or Devpost submission is implied by this draft.

# Assumptions

- The Syntax Summit source spec is the project brief. Its stricter three-minute cap governs the demo script; no video was recorded and no Devpost entry was submitted.
- One CLI run reads a local UTF-8 rules file and a local UTF-8 JSON or CSV file. There is no service, network access, environment configuration, or Docker requirement.
- Records are processed in data order; rules are processed in file order. A record index is zero-based. `rules_evaluated` counts distinct rules in the program, not record–rule pairs. Every matching rule emits one alert.
- A schema, when supplied, is closed for DSL references and all declared paths must be present and correctly typed on each record. Extra input fields are ignored. `any` defers operation checks to runtime. Without a schema, the checker infers constraints across rules without requiring a predeclared field; missing fields are errors only when accessed.
- Numbers use finite binary64 for comparisons and arithmetic, not decimal accounting. Use integer minor units within binary64's exact integer range (up to 2⁵³) where precision matters; examples are synthetic, not financial or legal advice.
- CSV uses a header and auto-coerces JSON-form numbers and lowercase booleans even when quoted. JSON is preferable when exact text typing matters.
- A parse, validation or evaluation error aborts the command; no partial alert output is emitted. Public repository creation and the PR are deferred pending approval.

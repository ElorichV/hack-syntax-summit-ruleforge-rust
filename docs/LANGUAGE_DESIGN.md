# RuleForge language design

## Grammar (EBNF)

Whitespace separates tokens where needed and is otherwise ignored. From a `#` outside a string to the end of the line is a comment. End of input is implicit.

~~~ebnf
program     = [ schema ], { rule } ;
schema      = "schema", "{", [ field, { ",", field }, [ "," ] ], "}" ;
field       = path, ":", ( "number" | "string" | "bool" | "any" ) ;
rule        = "rule", string, "severity", severity, "{",
              "when", expr, "alert", template, "}" ;
severity    = "low" | "medium" | "high" | "critical" ;

expr        = conjunction, { "or", conjunction } ;
conjunction = negation, { "and", negation } ;
negation    = "not", negation | comparison ;
comparison  = sum, [ ( "==" | "!=" | "<" | "<=" | ">" | ">=" | "in" | "contains" ), sum ] ;
sum         = product, { ( "+" | "-" ), product } ;
product     = unary, { ( "*" | "/" ), unary } ;
unary       = "-", unary | primary ;
primary     = number | string | "true" | "false" | path | list | "(", expr, ")" ;
list        = "[", [ expr, { ",", expr }, [ "," ] ], "]" ;

path        = identifier, { ".", identifier } ;
identifier  = ( ascii-letter | "_" ), { ascii-letter | digit | "_" } ;
number      = digit, { digit }, [ ".", digit, { digit } ] ;
string      = '"', { string-char | escape }, '"' ;
escape      = '\n' | '\r' | '\t' | '\"' | '\\' ;
~~~

`ascii-letter` is A–Z or a–z; `digit` is 0–9. Keywords are reserved in schema and expression paths. A `string-char` is any Unicode scalar except a double quote, backslash, CR, or LF. A `template` is a string whose decoded contents are scanned as follows:

~~~ebnf
template-content = { non-brace-character | "{{" | "}}" | "{", path, "}" } ;
~~~

Doubled braces emit a literal brace. A placeholder must close on the same source line, contains no whitespace, and is checked against the schema if one is declared. Left-associative arithmetic/logical operators fold from the left. Comparisons do not chain: use `x > 0 and x < 10`. Parentheses override precedence. A program may contain no rules and a rule may have an empty alert. The parser limits each condition to 256 recursive expression entries to bound stack use.

## Type rules

| Construct | Operands | Result |
| --- | --- | --- |
| `when` | bool | evaluated as the match condition |
| `and`, `or`, `not` | bool | bool |
| `+`, `-`, `*`, `/`, unary `-` | number | number |
| `==`, `!=` | same scalar type (number, string, or bool) | bool |
| `<`, `<=`, `>`, `>=` | two numbers or two strings | bool |
| `contains` | two strings (case-sensitive substring) | bool |
| `in` | scalar and list; elements of the same scalar type | bool |

The checker rejects duplicate rule names and duplicate schema paths. With a schema, all referenced paths must be declared. Without one, repeated references share inferred type constraints; operations reject contradictions but do not require data during checking. A dynamic list is checked against its left operand at evaluation. A declared `any` can hold any JSON value but does not bypass runtime type checks. There are no implicit conversions in expressions.

## Data and evaluation

- JSON uses RFC 8259 syntax, including exponents, escaped control characters and paired Unicode surrogates. Top-level input is an object or an array of objects. For duplicate object keys, the last wins; invalid Unicode surrogates are rejected. Nesting is bounded to 128 levels. Numeric input is kept as text until used in an operation, at which point it is interpreted as finite IEEE 754 binary64.
- CSV supports RFC 4180 quoting, escaped double quotes, quoted newlines, CRLF and LF line endings, and optional final line break. The header is required for nonempty CSV and row width must match. Header paths use dots to construct nested objects; empty segments, duplicate paths and parent/leaf collisions are errors. Cells are not trimmed. JSON-number spellings and lowercase booleans are coerced; other cells remain strings, including empty cells.
- A schema validates declared fields before any rule runs for a record. Without one, fields are validated as they are used. Boolean operators short-circuit. Strings compare lexicographically and case-sensitively. No arithmetic silently returns infinity or NaN.
- Alert placeholders insert strings directly; other values use compact JSON. Output ordering follows record order and then rule order. No clock or randomness is consulted. Evaluation stops on the first error and produces no partial JSON.

## Diagnostics

The lexer retains 1-based source lines and Unicode scalar columns, including positions inside alert strings. The CLI shows the file, an error code, a source line and caret, and a concrete next action. Keywords and schema fields use nearest spelling suggestions for small edit distances. The `L`, `P`, `T`, `D`, and `R` prefixes identify lexing, parsing, type checking, data parsing, and runtime errors respectively. Runtime errors point to the rule or schema reference and identify the affected record index.

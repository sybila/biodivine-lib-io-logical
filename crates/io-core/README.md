# biodivine-lib-io-core

Shared building blocks for the Biodivine model I/O libraries: diagnostics, source spans, input
preparation, and the expression layer (tokenizer, dialect-driven parser, printer) that the format
crates build on. This crate is format-agnostic: it knows nothing about any particular model file
format and contains no rule of any one format.

## What the crate supports

- `TextInput`: the input preparation every text parser starts from — a leading byte-order mark
  is removed, byte offsets resolve to 1-based line and character columns exactly, for all three
  line-ending styles (LF, CRLF, CR) and for multi-byte characters. The text can also be read line
  by line.
- `Span`, `Position`, `Diagnostic` (a stable kebab-case code, a severity, a span and a message),
  `ParseError` (never empty; holds **all** diagnostics of a failed parse, so one file yields all
  of its problems together) and `Parsed<T>` (the value plus the warnings of a parse that
  succeeded with complaints).
- One expression tokenizer, parser and printer for every format, all driven by a `Dialect`: the
  operators (symbol, precedence, associativity, number of operands), the identifier and character
  classes, the numeric literals and the function calls, described in pure data. Each format
  defines its own dialect, and the printer adds only the parentheses that are needed.
- "And" and "or" with any number of operands: `a & b & c` is one node of the expression. The depth
  of an expression is limited, so deeply nested input gives a diagnostic, never a stack overflow.

## What this crate does not support

- Any knowledge of a model format: the format crates (`biodivine-lib-io-aeon`,
  `biodivine-lib-io-bnet` and their siblings) define the dialects and the diagnostics of their
  formats on top of these types.

## Example

```rust
use biodivine_lib_io_core::{Associativity, Dialect, Operator, parse_expression};

// `!` binds tightest, then `^`, then `&`, then `|`.
let dialect = Dialect::builder()
    .with_operator(Operator::nary("|", 1))
    .with_operator(Operator::nary("&", 2))
    .with_operator(Operator::binary("^", 3, Associativity::Right))
    .with_operator(Operator::prefix("!", 4))
    .build()
    .expect("the operators are valid");

let tree = parse_expression(&dialect, "!a & b ^ c").expect("valid").into_value();
assert_eq!(dialect.print_expression(&tree), "!a & b ^ c");
```

## License

MIT. See the `LICENSE` file at the root of the repository.

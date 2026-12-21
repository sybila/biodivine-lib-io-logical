# biodivine-lib-io-core

Shared building blocks for the Biodivine model I/O libraries: diagnostics, source spans, input
preparation, and the expression layer (tokenizer, dialect-driven parser, printer) that the format
crates build on. This crate is format-agnostic: it knows nothing about any particular model file
format and contains no rule of any one format.

## What the crate supports

- `TextInput`: the input preparation every text parser starts from — a leading byte-order mark
  is removed, byte offsets resolve to 1-based line and character columns exactly, for all three
  line-ending styles (LF, CRLF, CR) and for multi-byte characters.
- `Span`, `Position`, `Diagnostic` (a stable kebab-case code, a severity, a span and a message),
  `ParseError` (never empty; holds **all** diagnostics of a failed parse, so one file yields all
  of its problems together) and `Parsed<T>` (the value plus the warnings of a parse that
  succeeded with complaints).
- One expression tokenizer, parser and printer for every format, all driven by a `Dialect`: the
  operators (symbol, precedence, associativity, arity), the identifier and character classes, the
  numeric literals, the function calls and the nesting limit, described in pure data. Each format
  defines its own dialect; the printer writes minimal parentheses. The walk over a parsed
  expression is iterative, so a chain of 100,000 operators parses, prints, compares, clones,
  hashes, debugs and drops without overflowing the stack; nesting deeper than the dialect's limit
  is the `nesting-too-deep` diagnostic, never an abort.

## What this crate does not support

- Any knowledge of a model format: the format crates (`biodivine-lib-io-aeon`,
  `biodivine-lib-io-bnet` and their siblings) define the dialects and the diagnostics of their
  formats on top of these types.

## Example

```rust
use biodivine_lib_io_core::{Associativity, Dialect, Operator, parse_expression};

// A dialect with `!` binding tightest, then `^`, then `&`, then `|`; all binary operators
// group to the right.
let dialect = Dialect::builder()
    .with_operator(Operator::binary("|", 1, Associativity::Right))
    .with_operator(Operator::binary("&", 2, Associativity::Right))
    .with_operator(Operator::binary("^", 3, Associativity::Right))
    .with_operator(Operator::prefix("!", 4))
    .build()
    .expect("the operators are valid");

let tree = parse_expression(&dialect, "!a & b ^ c").expect("valid").into_value();
assert_eq!(dialect.print_expression(&tree), "!a & b ^ c");
```

## Verification

`make verify` runs the fast tier of the gates (see the repository's `AGENTS.md` for the four tiers; `make verify-corpus` adds every corpus-gated suite): formatting, clippy with warnings denied, the test suites (which
include the deep-chain and round-trip property tests and run without any external data), a real
build on the minimum supported Rust version (1.95.0), and rustdoc with warnings denied.

## Licence

MIT. See the `LICENCE` file at the root of the repository.
# biodivine-lib-io-aeon

Reading and writing the `.aeon` format: a text format for Boolean networks, in which each line
is a regulation between two variables or an update function of one variable, with comments
(`#` lines) and annotations (`#!` lines) as part of the model. The grammar is the one of the
reference implementation of the format (`biodivine-lib-param-bn`).

```text
File     = { Line };
Line     = Comment | Annotation | Regulation | UpdateFunction;
Comment  = "#" { any character except a line break };
Annotation = "#!" { PathSegment ":" } [ Value ];
Regulation = Name "-" Sign [ "?" ] Name;
Sign     = ">" | "|" | "?";
UpdateFunction = "$" Name ":" Expression;
```

Names are Unicode letters and numbers, `_`, `{` and `}` — one definition of the name, everywhere
in the file. Every binary operator groups to the **right**; the precedence, from loosest to
tightest, is `<=>`, `=>`, `|`, `&`, `^`, and `!` binds tightest of all. The constants of the
format are `true`, `false`, `0` and `1` (and the legacy `True`, `False`, accepted with a
warning); those words can never name a variable. Functions may take uninterpreted parameters: a
name that is not a variable is a function name, and every use of it must take the same number of
arguments.

## What this crate supports

- regulations with their sign (`>`, `|`, `?`) and their observability mark (a trailing `?`); the
  format has no regulation thresholds;
- update functions with uninterpreted function parameters;
- comments and annotations, kept as part of the model in file order, with the annotation
  language of the format (path segments, plain or backtick-escaped, and values);
- round trips: for every model `m`, `parse(m.to_string())` equals `m` — only whitespace,
  redundant parentheses and the spelling of equivalent operators are lost.

## What this crate does not support

- multi-valued variables: the format this crate reads is the Boolean one. Nothing in the model
  assumes or forbids more than the file says, and no other part of the workspace may assume that
  an `.aeon` model is Boolean.
- temporal or probabilistic extensions: none are defined by the grammar.
- the conversion to and from other model formats: that is the business of
  `biodivine-lib-io-logical`, whose `aeon` feature brings this crate in.

## Example

```rust
use biodivine_lib_io_aeon::{AeonModel, Sign};

let model = AeonModel::parse(
    "# the toggle\nv_a -> v_b\nv_b -| v_a\n$v_a: v_b\n$v_b: !v_a\n",
)
.expect("valid")
.into_value();

let regulation = model.regulations().next().expect("one regulation");
assert_eq!(regulation.sign(), Sign::Positive);

let again = AeonModel::parse(&model.to_string()).expect("still valid").into_value();
assert_eq!(again, model);
```

## Verification

`make verify` runs the fast tier of the gates (see the repository's `AGENTS.md` for the four tiers; `make verify-corpus` adds every corpus-gated suite): formatting, clippy with warnings denied, the test suites (which
run without any external data; the corpus suite reads `BIODIVINE_CORPUS` and self-skips with a
printed message when it is unset), a real build on the minimum supported Rust version (1.95.0),
and rustdoc with warnings denied. Every problem of a parse is reported with its position, and a
parse recovers at the next line, so one file yields all of its diagnostics together; the codes
are listed in the crate documentation.

## Licence

MIT. See the `LICENCE` file at the root of the repository.
# biodivine-lib-io-booleannet

Reading and writing the BooleanNet format: a text format for Boolean networks, in which every
line updates one variable to a Boolean expression of the others, and may also fix the order in
which the updates run (a *rank*) and the value a variable starts with. The format is the one of
the Python package *BooleanNet*; its reference implementation (`tokenizer.py` and
`ruleparser.py`) defines the syntax.

```text
File        = {Statement Newline};
Statement   = [Rank] Update | Initial | Comment;
Rank        = Integer ":";                  (* `5:` orders the updates; bigger runs first *)
Update      = Name "*" "=" Expression;      (* `x* = f` updates `x` to the value of `f` *)
Initial     = Name { "=" Name } "=" ("True" | "False" | "Random");
Comment     = "#" rest-of-line;
Expression  = Name | "True" | "False" | "Random"
            | "not" Expression
            | "(" Expression ")"
            | Expression "and" Expression
            | Expression "or" Expression;
Name        = [a-zA-Z_+-] [a-zA-Z0-9_+-]*;  (* not a reserved word *)
```

`and` binds tighter than `or`, and `not` tighter than both. A name may contain `+` and `-`, as
in `Ca2+c` or `IL-2`; the words `and`, `or`, `not`, `True`, `False` and `Random` are reserved.
The update marker `*` distinguishes an update rule from an initial value: `x = x` initialises
`x` to itself, while `x* = x` is the rule that leaves `x` unchanged — the way an input is written
in this format.

## What this crate supports

- rules with their ranks, initial values (including chained `A = B = True` and `Random`), and
  comments, all kept in the order of the file and written back;
- the names the format allows, `+` and `-` included, kept as written;
- `A* = 1`: a numeric constant is outside the grammar, kept with the warning
  `number-outside-grammar`;
- round trips: for every model `m`, `parse(m.to_string())` equals `m`.

## What this crate does not support

- lines that are not rules, initial-value statements or comments: they are reported
  (`invalid-statement`), never skipped silently;
- the conversion to and from other model formats: that is the business of
  `biodivine-lib-io-logical`, whose `booleannet` feature brings this crate in.

## Example

```rust
use biodivine_lib_io_booleannet::{BooleannetModel, InitialValue};

let model = BooleannetModel::parse(
    "# a two-gene network\n\
     A = B = True\n\
     1: A* = not B\n\
     2: B* = A and B\n",
)
.expect("valid")
.into_value();

let names: Vec<_> = model.variables().map(|v| v.to_string()).collect();
assert_eq!(names, ["A", "B"]);
assert_eq!(model.rules().next().expect("one rule").rank(), Some(1));
assert_eq!(
    model.find_initial_value(&"B".parse().unwrap()),
    Some(InitialValue::True)
);

let again = BooleannetModel::parse(&model.to_string()).expect("still valid").into_value();
assert_eq!(again, model);
```

## Verification

`make verify` runs the fast tier of the gates (see the repository's `AGENTS.md` for the four tiers; `make verify-corpus` adds every corpus-gated suite): formatting, clippy with warnings denied, the test suites (which
run without any external data; the corpus suite reads `BIODIVINE_CORPUS` and self-skips with a
printed message when it is unset; the lexer-comparison suite checks this crate's lexer against a
self-contained reproduction of the reference tokenizer on the same inputs), a real build on the
minimum supported Rust version (1.95.0), and rustdoc with warnings denied.

## Licence

MIT. See the `LICENCE` file at the root of the repository.
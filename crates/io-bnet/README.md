# biodivine-lib-io-bnet

Reading and writing the `.bnet` format: a text format for Boolean networks, in which the first
line is a header and every following line gives one target of the network, a Boolean function of
the other variables, and — in a probabilistic network — the probability of that rule. The
grammar is the one of the R package BoolNet, documented in its `loadNetwork` manual page.

```text
Network           = Header Newline {Rule Newline | Comment Newline};
Header            = "targets" Separator "factors";
Rule              = GeneName Separator BooleanExpression [Separator Probability];
Comment           = "#" String;
BooleanExpression = GeneName
                    | "!" BooleanExpression
                    | "(" BooleanExpression ")"
                    | BooleanExpression " & " BooleanExpression
                    | BooleanExpression " | " BooleanExpression
                    | "all(" BooleanExpression {"," Expression} ")"
                    | "any(" BooleanExpression {"," Expression} ")"
                    | "maj(" BooleanExpression {"," Expression} ")"
                    | "sumgt(" BooleanExpression {"," Expression} "," Integer ")"
                    | "sumlt(" BooleanExpression {"," Expression} "," Integer ")";
Separator         = ",";
```

## What this crate supports

- the whole grammar above, including the functions `all`, `any`, `maj`, `sumgt` and `sumlt`, and
  the constants `0` and `1`;
- probabilistic networks: several rules for one target, each with an optional probability in
  `[0, 1]`. The model keeps every rule and its probability; converting a probabilistic model to
  a format without probabilities is refused by the converter, not by this crate;
- comments (`#` lines), kept as part of the model and written back;
- the header spellings `targets, factors` and `targets, functions`, with either a third column
  `probabilities`, in any case and spacing;
- `=>` as an abbreviation of implication: outside the grammar, accepted with the warning
  `operator-outside-grammar` and written back as it was read;
- round trips: for every model `m`, `parse(m.to_string())` equals `m`.

## What this crate does not support

- **temporal syntax** — time delays (`A[-1]`), temporal iterators and the temporal operators
  `timeis`, `timegt`, `timelt`, `timeStep` and `time`: these belong to the extended symbolic
  format of BoolNet, not to the truth-table format. They are recognized and rejected with the
  code `temporal-syntax`;
- the conversion to and from other model formats: that is the business of
  `biodivine-lib-io-logical`, whose `bnet` feature brings this crate in.

## Example

```rust
use biodivine_lib_io_bnet::BnetModel;

let model = BnetModel::parse(
    "targets, factors\nGene1, !Gene2 | !Gene3\nGene2, Gene3 & Gene4\nGene3, Gene2 & !Gene1\nGene4, 1\n",
)
.expect("valid")
.into_value();

let names: Vec<_> = model.variables().map(|v| v.to_string()).collect();
assert_eq!(names, ["Gene1", "Gene2", "Gene3", "Gene4"]);

let again = BnetModel::parse(&model.to_string()).expect("still valid").into_value();
assert_eq!(again, model);
```

## Verification

`make verify` runs the fast tier of the gates (see the repository's `AGENTS.md` for the four tiers; `make verify-corpus` adds every corpus-gated suite): formatting, clippy with warnings denied, the test suites (which
run without any external data; the corpus suite reads `BIODIVINE_CORPUS` and self-skips with a
printed message when it is unset), a real build on the minimum supported Rust version (1.95.0),
and rustdoc with warnings denied. Every problem of a parse is reported with its position; the
codes are listed in the crate documentation.

## Licence

MIT. See the `LICENCE` file at the root of the repository.
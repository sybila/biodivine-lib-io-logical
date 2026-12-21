# biodivine-lib-io-maboss

Reading and writing the MaBoSS format: a Boolean-network model is a `.bnd` file — the network,
with every node's attributes — beside any number of `.cfg` files, the run configurations with
the parameter values, the initial states and the run settings. **The rates define the dynamics,
not the `logic` attribute**: with the parameter values of a configuration, the Boolean function
of a node `x` is `(!x & rate_up > 0) | (x & !(rate_down > 0))`; `derive_functions` derives it
for every node and reports whether the `logic` attribute agrees.

## What the format can express

- node declarations with every attribute — `logic`, `rate_up`, `rate_down`, `init`, `init_cond`
  and any other name the file gives them — compact declarations, the `targets , factors` header
  of the old `.bnet` shape, `SINGLE_EXPRESSION`, and comments of the three kinds the file
  writes (`//`, `/* */`, `#` at the beginning of a line);
- rate expressions over node names, parameters `$name`, attribute aliases `@name`, numbers,
  calls of the functions a user links into the simulation, the arithmetic and comparison
  operators, and the conditional `c ? a : b`;
- a `.cfg` file: parameter assignments, run settings, node attributes (`istate` included),
  schedules, initial-state groups (`[A, B].istate = 0.5[0], 0.5[1];`), the empty declaration.

## What this crate supports

- reading a model (`read_parts`, the multi-file form, and `FromStr` for the single-`.bnd` case)
  and writing it back (`write_parts`, `Display`), with round trips: for every model `m`,
  `parse(m.to_string())` equals `m`;
- the semantics of the rates: `derive_functions` derives the Boolean function of every node
  from its rates and the parameter values of a configuration, names every parameter without a
  value and every rate whose sign is not decidable from zero tests;
- the evaluation of a prepared expression — `evaluate` with `EvalIssue` — the meaning of every
  operator of the format as the reference engine gives it;
- population models are recognized and rejected with their own code: a model of a population of
  cells is a different format, and the reference implementation reads it with a different
  parser.

## What this crate does not support

- the population models above;
- the simulation: the derived function is the function of one step of the dynamics; the
  stochastic timing of the flips is the business of the simulator;
- the conversion to and from other model formats: that is the business of
  `biodivine-lib-io-logical`, whose `maboss` feature brings this crate in.

## Example

```rust
use biodivine_lib_io_maboss::{BndModel, DerivationOptions, ParameterValues};

let model = BndModel::parse(
    "node a { rate_up = 1; rate_down = 0; }\nnode b { rate_up = 0; rate_down = 1; }\n",
)
.expect("a valid network")
.into_value();

// The rates give the dynamics: with no parameters to evaluate, the derivation reads both
// nodes — `a` is always on, `b` always off.
let derivation = model
    .derive_functions(&ParameterValues::new(), &DerivationOptions::new())
    .expect("the rates decide");
assert_eq!(derivation.nodes().len(), 2);
```

## Verification

`make verify` runs the fast tier of the gates (see the repository's `AGENTS.md` for the four tiers; `make verify-corpus` adds every corpus-gated suite): formatting, clippy with warnings denied, the test suites, a real
build on the minimum supported Rust version (1.95.0), and rustdoc with warnings denied. The
acceptance suite reads every `.bnd` and `.cfg` file of the MaBoSS reference repository
(`BIODIVINE_MABOSS`, `MABOSS_REQUIRE=1` to require it) and asserts that each one parses and
round trips, or is one of the files it lists with its exact reason.

## Licence

MIT. See the `LICENCE` file at the root of the repository.
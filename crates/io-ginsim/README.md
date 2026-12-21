# biodivine-lib-io-ginsim

Reading and writing the GINsim format: the `.zginml` archive of the GINsim modeling environment,
which holds a `regulatoryGraph.ginml` document — the model — beside the files GINsim keeps for
its own tools (the initial states, the perturbations, the simulation parameters, the
bibliography), every one of them kept as bytes.

## What the format can express

- variables (`<node>` elements), with a maximum level, a display name and an input flag;
- regulations (`<edge>` elements), with the levels of the source at which they act and a sign, or
  a per-level list of signs in the `effects` attribute;
- two encodings of the update function of a node, both allowed at once: `<parameter>` entries
  that name the incoming edges whose presence selects a level, and `<value>` elements that hold
  the Boolean or multi-valued expression of a level. A level written after a colon in an
  expression, `A:1`, refers to an *edge* from `A`, not to a threshold;
- annotations (links and comments) on the graph, the nodes and the edges;
- named node and edge styles, and the layout of every element, in either of the two
  representations the format uses (the attributes of GINsim 3, or the shape children of
  GINsim 2);
- named initial states and the values of the inputs;
- a document type declaration naming one of the DTDs of the GINML format. Reading resolves the
  declaration against a local table of the identifiers GINsim writes; **no reading path ever
  fetches anything**.

## What this crate supports

- reading a `.zginml` archive (`read_bytes`, `read_path` or `read_parts`) with limits on the
  archive size and the document depth that `ReadOptions` raises;
- writing it back (`write_bytes`, `write_path`, `write_parts`): the model document is regenerated
  from the structured model, every other archive entry passes through byte for byte, and the
  output is deterministic — the same model always gives the same bytes, and reading what was
  written gives an equal model;
- editing a model in place: the variables, the edges, both kinds of update function, the
  annotations and the initial states;
- the semantics of the rules: `update_function` reads the update behaviour of a variable —
  ordered terms over conditions on levels — from the expression rules, from the parameter
  entries, or from both, by the rule the format's own behaviour establishes;
  `docs/ginsim-semantics.md` documents the semantics with its evidence;
- everything else the archive holds, kept as it was, so that writing a model back gives the
  archive it came from.

## What this crate does not support

- the conversion to and from other model formats: that is the business of
  `biodivine-lib-io-logical`, whose `ginsim` feature brings this crate in.

## Example

```rust
use biodivine_lib_io_ginsim::{Edge, ExpressionTerm, GinsimModel, Sign, Variable};

let mut model = GinsimModel::new();
model
    .add_variable(
        Variable::builder("A").with_expression_term(1, ["B"]).build(),
    )
    .expect("a fresh graph");
model.add_variable(Variable::builder("B").build()).expect("a fresh graph");
model
    .add_edge(Edge::builder("B", "A").with_sign(Sign::Positive).build())
    .expect("both variables exist");

// The edit: `A` now updates to `!B`.
model
    .set_expression_terms("A", vec![ExpressionTerm::new(1, vec!["!B".to_string()])])
    .expect("A exists");

let bytes = model.write_bytes();
let again = GinsimModel::read_bytes(&bytes)
    .expect("the written archive holds a model")
    .into_value();
assert_eq!(again, model);
```

## Verification

`make verify` runs the fast tier of the gates (see the repository's `AGENTS.md` for the four tiers; `make verify-corpus` adds every corpus-gated suite): formatting, clippy with warnings denied, the test suites (which
run without any external data; the corpus suite reads `BIODIVINE_CORPUS` and self-skips with a
printed message when it is unset), a real build on the minimum supported Rust version (1.95.0),
and rustdoc with warnings denied. A test asserts that the crate carries no network-capable
dependency and that no reading path resolves a document type beyond the local table.

## Licence

MIT. See the `LICENCE` file at the root of the repository.
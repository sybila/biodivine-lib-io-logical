# Design decisions

This document records the structural decisions of these libraries and the reasons for them, so
that a reader can tell a deliberate choice from an oversight. It is written for someone who has
never seen the surrounding project; the decisions stand on their own merits.

## 1. One crate per format, one repository for all of them

The workspace holds one crate per file format, plus a small shared crate and a crate that ties the
formats together:

```text
biodivine-lib-io-logical/
  crates/
    io-core/           biodivine-lib-io-core           diagnostics, spans, expression parsing
    io-aeon/           biodivine-lib-io-aeon
    io-bnet/           biodivine-lib-io-bnet
    io-booleannet/     biodivine-lib-io-booleannet
    io-tabular-qual/   biodivine-lib-io-tabular-qual   feature `xlsx`
    io-ginsim/         biodivine-lib-io-ginsim         uses biodivine-lib-xml-dom
    io-maboss/         biodivine-lib-io-maboss
    io-logical/        biodivine-lib-io-logical        LogicalModel and all conversions
  biodivine-lib-io-logical-py-sys/
```

The SBML and BMA formats keep their own existing repositories
(`biodivine-lib-sbml`, `biodivine-lib-io-bma`) and are joined here as dependencies, not absorbed.

A crate boundary keeps the formats independent: each format has its own version and can move to
its own repository later without dragging the others along. One repository avoids repeating CI,
wrappers and documentation for each crate. The Python binding crate (`biodivine-lib-io-logical-py-sys`)
lives at the top level so that it can depend on the whole workspace as one unit.

## 2. Dependencies point one way

```text
io-core <- format crates <- io-logical -> biodivine-lib-sbml, biodivine-lib-io-bma,
                                        -> biodivine-lib-xml-dom
```

- A format crate depends on `io-core` and on nothing else from this project — except that
  `io-ginsim` uses the XML DOM library (`biodivine-lib-xml-dom`), because the GINsim archive is
  XML. It never mentions `LogicalModel` or another format.
- `io-logical` uses the XML DOM library too, behind its `sbml` feature: the RDF annotations of an
  SBML document (the BioModels vocabulary, the `identifiers.org` URLs, the vCard people) are built
  and read there, because `biodivine-lib-sbml` exposes the annotations of an element only as raw
  XML. The workspace `[patch.crates-io]` resolves every copy of the library to the one local
  checkout, as it does for `io-ginsim`.
- `io-logical` has one Cargo feature per format: `aeon`, `bnet`, `booleannet` (on by default), and
  `tabular-qual`, `xlsx`, `ginsim`, `maboss`, `sbml`, `bma` (off by default). A downstream user
  pays for the formats they use, and the default build stays small.
- The crate that owns the older `.aeon`, `.bnet` and BooleanNet parsers
  (`biodivine-lib-param-bn`) delegates to the format crates, so the dependency runs
  `io-aeon`/`io-bnet`/`io-booleannet` <- `biodivine-lib-param-bn`. `io-logical` must not depend on
  `biodivine-lib-param-bn` directly, and `biodivine-lib-param-bn` must not depend on `io-logical`:
  that would be a cycle.
- `io-core` stays small. Something belongs there only if at least two format crates use it.

One-way dependencies keep the build order simple, let each crate be tested alone, and make the
delegation in `biodivine-lib-param-bn` possible without a cycle.

## 3. Every format has its own model, and parsing never converts

A format model holds what its file says: order, comments, annotations, ranks, initial values,
rates, layout, original names. Only whitespace, redundant parentheses and the spelling of
equivalent operators may be lost. For every model `m`, `parse(m.to_string()) == m`: reading a file,
writing it back and reading again must give the same model. Conversion between formats is a separate
step that happens only when the user asks for it, never as a side effect of parsing.

This keeps information from being destroyed before the user knows it exists, and makes the
round-trip property above checkable for every format independently.

## 4. All conversions go through one intermediate model

Conversions go through `LogicalModel`, a format-neutral intermediate model, so that `n` formats
need `n` converters (each to and from the intermediate model) rather than `n²`. Adding a format
means writing two converters, and every existing pair of formats starts working at once.

## 5. Conversions never lose information silently

A conversion returns a `Conversion<T>`: the converted value together with a `ConversionReport`.
Each report entry has a stable kebab-case code, the affected variable, and a message. If the
*dynamics* of the model would change, the conversion is an error unless an option explicitly asks
for it. Everything else that is dropped or rewritten — a comment, a layout position, a renamed
variable — is a report entry, never a silent loss.

## 6. Parsers report every problem, with its position

A parser recovers at the next line or element and returns all diagnostics together, each with a
line and a column. Unknown content is never skipped silently. Syntax that lies outside a format's
own grammar but that older parsers in this ecosystem accepted (for example `=>` in `.bnet` files)
is accepted with a warning, so that existing files keep working while the user learns what the
format really allows.

## 7. The expression parser is shared, its rules are not

`io-core` has one expression parser that takes a `Dialect`: operators, precedence, associativity,
identifiers, literals and calls. Each format defines its own dialect, because the same operator
spelling can mean different things in different formats. Nesting deeper than 1,000 is a
diagnostic, and no code path may overflow the stack — including printing, comparing, cloning and
dropping a chain of 100,000 operators. Sharing the parser means the stack-safety and diagnostics
work is done once, for every format; keeping the dialects separate means each format keeps its own
semantics.

Two decisions make this concrete:

- **Nesting means grouping constructs, not depth.** The limit counts how many parenthesised
  groups, call argument lists and prefix-operator applications are open at the same time. A flat
  chain `a & a & ...` a hundred thousand times long opens one group and is not nesting: it parses
  to a tree a hundred thousand levels deep, and that tree must survive the whole pipeline. The
  limit therefore protects against pathological *input shape*, while stack safety protects against
  the *tree* that any input can produce.
- **The tree is a boxed enum, and every recursive-looking operation is iterative.** `Drop`,
  `Clone`, `PartialEq`, `Hash`, `Debug` and the printer are implemented over explicit work stacks
  (and `Clone` rebuilds the tree breadth-first in reverse), because derived implementations and
  recursive descent overflow an ordinary thread stack on a deep chain. The parser itself is a
  precedence parser with explicit stacks for operands and for operators and open groups. The cost
  is hand-written trait implementations; the benefit is that no input can abort a process.

## 8. Semantics of the intermediate model

- A variable has an identifier, an optional display name, levels `0..=max_level`, an optional
  initial level, an optional position, and annotations (qualifier and resource pairs, and notes).
- Its update function is *unknown* (an input if it has no regulators, otherwise partially
  specified), or an ordered list of `(level, condition)` terms and a default level. The first term
  that holds wins.
- Conditions are Boolean expressions over comparisons `variable op level`, constants, and calls of
  uninterpreted functions, which only the `.aeon` format has.
- A regulation has a source, a target, an optional threshold, a sign (positive, negative, dual,
  unknown) and an essentiality (yes, no, unknown).
- Variables keep the order of the source file.

## 9. Rules per format

Each format has its own conventions where the intermediate model needs one:

- *TabularQual:* terms are ordered by descending level, which is what its documentation intends.
- *SBML-qual:* terms keep document order, and conflicting terms give a `conflicting-terms`
  warning. On export, overlapping terms are made disjoint by conjoining each condition with the
  negation of the earlier ones; terms that are already disjoint are written unchanged.
- *`.bnet`:* constants are `0` and `1`. Probabilistic models parse, but do not convert.
- *Inputs* are written to `.bnet`, BooleanNet and MaBoSS as identity functions. An option omits
  them where the format allows it, but an input that nothing references is always written, so it
  cannot disappear. Reading `x, x` gives an identity function.
- *Names* that a target format cannot express are an error by default. A `rename` option rewrites
  them injectively, and the report contains the mapping.
- *GINsim:* a level written after a colon in an expression refers to an **edge**, not to a
  threshold. All content of the archive is read; the model, its layout, its annotations and its
  initial states are written, and other entries (perturbations, simulation settings) are kept when
  a GINsim model is edited and saved, and reported when one is converted.
- *MaBoSS:* a model is a `.bnd` and an optional list of `.cfg` files. The rates define the
  dynamics, not the `logic` attribute. With parameter values from the configuration, the Boolean
  function of `x` is `(!x & rate_up > 0) | (x & !(rate_down > 0))`. The loss of the rates is
  reported, and so is a `logic` attribute that disagrees. If a parameter has no value, or a rate is
  not decidable from zero tests, the conversion gives an error that names it. On export,
  `rate_up = @logic ? $u_x : 0` and `rate_down = @logic ? 0 : $d_x`, with all parameters set to 1
  in the `.cfg`.

## 10. Multi-valued to Boolean conversion

Turning a multi-valued model into a Boolean one is a feature of the intermediate model, so it works
for every format at once. Variable `x` with maximum level `m` becomes Boolean variables `x_b1`
through `x_bm`, and the value of a state is its highest active bit. Hence `x >= k` becomes
`x_bk | ... | x_bm`. With `t_k` the condition under which the function selects a level of at least
`k`, bit `k` updates to `(t_k & x_b(k-1)) | x_b(k+1)`, leaving out the bits that do not exist.
This moves the level one step at a time, which the documentation states. A conversion to a Boolean
format does this only when an option asks for it.

## 11. Technical choices

- Edition 2024 and `rust-version = "1.95"` in every crate. The verification script builds with
  1.95, so the floor is checked, not just declared.
- Parsers are hand-written.
- The only third-party crates are `thiserror` (errors), `csv` (CSV), `calamine` (read) and
  `rust_xlsxwriter` (write) for XLSX, `zip` for archives, and `biodivine-lib-xml-dom` for XML. A
  new dependency needs a reason in the commit message.
- Nothing contacts the network at run time.

## Current state

Every format crate and the intermediate model are implemented, and the Python layer
(`biodivine-lib-io-logical-py-sys`) mirrors the library: one Python class or function per Rust
item, the SBML converter taking and returning the SBML wrapper crate's classes, the GIL released
around parsing, writing and conversion. Dependencies are added as the functionality that needs
them lands; a dependency that cannot be resolved in an offline build environment is deferred rather
than faked, and is noted in the run's notes when that happens.

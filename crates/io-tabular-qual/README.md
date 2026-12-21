# biodivine-lib-io-tabular-qual

Reading and writing the TabularQual format: the spreadsheet format of TabularQual, in which a
model is a workbook (or a directory of CSV files) with four sheets — a Model sheet of
key–value fields, a Species sheet (variables, with their maximum and initial levels and their
annotations), a Transitions sheet (the update rules, one row per level of a target) and an
Interactions sheet (the regulations). The reference implementation is `tabularqual` (MIT,
Python); `SPEC-NOTES.md` quotes the specification's sheet and column definitions.

## What the format can express

- multi-valued variables: every species has a maximum level (`MaxLevel`) and an optional initial
  level (`InitialLevel`);
- update rules per target, one row per level, read back by descending level with the first
  matching row winning; the rule language has comparisons (`A >= 2`, written also as the
  threshold shorthand `A:2`), `&`, `^`, `!`, the keywords `TRUE` and `FALSE`, and quoted names
  for the names that are not identifiers;
- regulations with their sign (Interactions sheet);
- annotations: the Model sheet holds the model's fields (name, creators, dates, qualifiers), and
  species and interactions hold their own annotations and notes;
- a controlled vocabulary for the species type, the signs and the qualifiers; unknown values are
  kept and reported.

## What this crate supports

- the four sheets of the specification, their columns (including the repeated ones,
  `Relation1`, `Identifier2`, `Notes3`, …) and their controlled vocabulary;
- unknown sheets, columns, fields and rows: kept as ignored content, written back unchanged, and
  reported;
- rules by species id and by species name, quoted when the name is not SId-shaped; the threshold
  shorthand `A:2`; the keywords `TRUE` and `FALSE`; constant levels;
- the CSV directory or file-prefix form of the format, and a text form of a whole model that
  `TabularQualModel::parse` reads and `Display` writes, so `parse(m.to_string())` equals `m`;
- the XLSX workbook form, under the `xlsx` feature: a workbook and its CSV version give equal
  models;
- interoperation with the reference implementation of TabularQual (0.1.7): the comparison lives
  in `biodivine-lib-io-logical` (`tests/tabular_qual_reference.rs`), and every difference the
  comparison observed, with its deciding source, is explained in
  `docs/tabular-qual-differences.md`.

## What this crate does not support

- the conversion to and from other model formats: that is the business of
  `biodivine-lib-io-logical`, whose `tabular-qual` feature brings this crate in.

## Example

```rust
use biodivine_lib_io_tabular_qual::TabularQualModel;

let model = TabularQualModel::parse(
    "=== Species.csv\nSpecies_ID,Name,MaxLevel\nCI,CI,3\nCro,Cro,3\n\n\
     === Transitions.csv\nTransitions_ID,Target,Level,Rule\n\
     tr_Cro_3,Cro,3,!CI\n\
     tr_Cro_2,Cro,2,!CI:2\n\
     tr_Cro_1,Cro,1,!CI:3\n",
)
.expect("valid")
.into_value();

// The three rows of Cro are one update function, terms by descending level.
let cro = model
    .transitions_sheet()
    .expect("the Transitions sheet")
    .update_functions()
    .find(|f| f.target() == "Cro")
    .expect("Cro");
let levels: Vec<_> = cro.terms().iter().map(|t| t.level().value()).collect();
assert_eq!(levels, [3, 2, 1]);

let again = TabularQualModel::parse(&model.to_string()).expect("still valid").into_value();
assert_eq!(again, model);
```

## Verification

`make verify` runs the fast tier of the gates (see the repository's `AGENTS.md` for the four tiers; `make verify-corpus` adds every corpus-gated suite): formatting, clippy with warnings denied (the `xlsx` feature
included), the test suites, a real build on the minimum supported Rust version (1.95.0), and
rustdoc with warnings denied. The interoperation suite with the reference implementation runs
with `TABULARQUAL_REQUIRE=1`, where a missing interpreter fails the gate instead of skipping.

## Licence

MIT. See the `LICENCE` file at the root of the repository.
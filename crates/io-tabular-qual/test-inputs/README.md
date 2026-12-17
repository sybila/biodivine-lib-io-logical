# Test inputs of `biodivine-lib-io-tabular-qual`

## Copied from the reference implementation

The directories `toy_example/` and `faure2006/` hold CSV files copied unchanged from the
reference implementation of TabularQual (`reference/TabularQual/examples/`), which is licensed
under the MIT licence (see `reference/TabularQual/LICENSE`):

- `toy_example/` — `ToyExample_csv/` of the examples: the Boolean toy model of the
  specification, with all four sheets;
- `faure2006/` — `Faure2006/csv/` of the examples: the Fauré 2006 cell-cycle model, with all
  four sheets.

They are inputs that come from the reference implementation; everything else here is
hand-written. The tests read them with `TabularQualModel::read_path` and check the round trip and
a few semantic facts; they do not modify them.

## Hand-written

- `multivalued/` — a three-species multi-valued model in the shape of the specification's
  examples (the Cro/CI overlap of trap S2), with the threshold shorthand `!CI:3`, levels listed
  in ascending order in the file (the model orders the terms by descending level), initial
  levels and maximum levels;
- `quoted_names/` — species whose names are not SId-shaped, referenced in rules by quoted name
  and by id, and a target given as a quoted name (defect T3);
- `unknown_content/` — bare sheet names (the other fixtures use the `<prefix>_<Sheet>.csv`
  form); unknown columns (`Foo`, `Bar2`, `ExtraCol`), an unknown field (`Custom_field`), an
  unknown sheet (`Whatever`), the template's `README` and `Appendix` sheets, a row with cells
  beyond the header, unknown vocabulary values (`Weird`, `MAYBE`), and a species with only an id;
- `constants/` — a species without transitions (a constant), a species with the `Constant`
  column, and a species that is updated;
- `interactions/` — the Interactions sheet with the three signs of the vocabulary and an
  annotation cell with two comma-separated identifiers.
- `reference_xlsx/` — four workbooks copied unchanged from the examples of the reference
  implementation (MIT licence, see above): `ToyExample.xlsx` (the Boolean toy example, the plain
  one), `ToyExample_multivalue.xlsx` (its multi-valued variant), `ToyExample_useName.xlsx` (its
  variant whose rules reference species by name) and
  `ThieffryThomas1995_multivalue.xlsx` (the multi-valued example that exists only as a workbook,
  with the colon notation). The tests read them with
  `TabularQualModel::read_workbook_path` and check what the reference's own files contain (mixed
  cell types, the `Transition_ID` header spelling, quoted names, the colon notation); their own
  XLSX and CSV versions have drifted apart in the reference repository, so they are not compared
  with the CSV fixtures.

## The reference harness

- `reference_spreadsheet.py` — runs the installed reference implementation (`tabularqual` 0.1.7,
  MIT) over a model and prints a deterministic summary: `read-xlsx <workbook>`, `read-csv <dir>`
  and `write-xlsx <csv-dir> <out.xlsx>`. It is the other half of the interoperation test
  (`tests/xlsx_reference.rs`), which runs it as a subprocess; see the tests for how the
  interpreter is found and how the comparison is kept non-vacuous.

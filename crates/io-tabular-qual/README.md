# biodivine-lib-io-tabular-qual

Reading and writing Boolean and multi-valued models in the format of
[TabularQual](https://github.com/sys-bio/TabularQual). The format describes a model with
spreadsheets, and it has the same content as an SBML model with the package *qual*.

## Example

This example reads a model from two CSV files, replaces one rule, and writes the result.

```rust
use biodivine_lib_io_core::parse_expression;
use biodivine_lib_io_tabular_qual::{TabularQualModel, dialect};

let files = [
    ("Toy_Species.csv", "Species_ID,Name\nA,Protein A\nB,Protein B\n"),
    ("Toy_Transitions.csv", "Target,Rule\nA,!B\nB,A\n"),
];
let mut model = TabularQualModel::read_parts(files).expect("valid").into_value();

let mut transition = model.transitions()[0].clone();
let rule = parse_expression(dialect(), "A & !\"Protein B\"").expect("valid").into_value();
transition.set_rule(rule).expect("the format has all operators");
model.set_transition(0, transition).expect("all species are in the model");

let files = model.write_parts();
assert_eq!(files[1].0, "Transitions.csv");
assert!(files[1].1.contains("\"A & !\"\"Protein B\"\"\""));
```

## What the crate supports

- All sheets and columns of the format. Additional sheets and columns are kept.
- Directories with CSV files, texts of CSV files in memory, and Excel workbooks (`.xlsx`). The
  workbooks need the feature `xlsx`, which is off by default.
- All problems of a model are reported together, each with a line and a column.
- A model that is written and read again is equal to the original one.

The formatting of a workbook is not kept. Conversions to other formats will be a part of the crate
`biodivine-lib-io-logical`.

The documentation of the crate describes the format and lists the codes of all diagnostics. The
document [docs/tabular-qual.md](docs/tabular-qual.md) describes where the specification is not clear,
or where other tools behave differently.

## License

MIT. See the `LICENSE` file at the root of the repository.

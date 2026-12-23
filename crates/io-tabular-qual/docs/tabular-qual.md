# Notes on the TabularQual format

The [TabularQual project](https://github.com/sys-bio/TabularQual) describes the format in two
documents in its directory `doc`: the specification of the sheets (version 0.1.5), and the syntax of
the rules. It also has a converter between the format and SBML, which is written in Python. This
document calls it *the converter*.

The documents leave some questions open, and sometimes the converter does not follow them. This
document lists these cases, and says what `biodivine-lib-io-tabular-qual` does. The complete list of
sheets, operators and diagnostic codes is in the documentation of the crate.

## Sheets and columns

| Question | Converter | This crate |
| --- | --- | --- |
| Is the id of a transition in the column `Transitions_ID` or `Transition_ID`? The documents use both. | Reads `Transitions_ID`. | Reads both, writes `Transitions_ID`. |
| Can sheets, columns and fields exist that are not in the documents? | Ignores them. | Keeps them, with a warning. The sheets *README* and *Appendix* of the official template have no warning. |
| Can `Name` be used without `Species_ID`? | Creates an id from the name. | Keeps the row as it is. A row needs an id or a name. |
| Can a file have a name with a spelling mistake, such as `Transition.csv`? | Accepts some of them, with a warning. | It is an unknown sheet. |
| What do several creators, or several notes, in *Model* look like? | Fields with numbers, `Creator1`, `Creator2`. | The same. A field without a number is the same as number 1. |
| What if a field in *Model* is repeated? | Uses the last one. | The same, with a warning. |
| What if a cell with a Boolean value has another text than `True` or `False`? | Accepts, for example, `yes`, `t` and `1`. | Accepts the same texts. |
| What if a value is not in the list of allowed values, for example an unknown `Sign`? | Gives a warning. Removes the value, but keeps an unknown relation. | Keeps the text, with a warning. The method for the value returns `None`. |
| What does an empty `Level` mean? | The level 1. | The same. |

`Level`, `InitialLevel` and `MaxLevel` must be non-negative integers. A worksheet stores numbers as
decimal numbers, so the crate reads the number `1.0` in a workbook as `1`. The text `1.0` in a CSV
file is an error. An initial level above the maximum has a warning. The crate does not compare the
levels in rules with the maximum, because one of the official examples has rules with levels above
the maximum.

## Annotations

The columns `Relation1` and `Identifier1` belong together, and so do the columns with other numbers.

- The converter first removes empty cells, and then pairs the remaining cells by their order. When a
  relation is missing, the later relations move to other identifiers. The crate pairs the columns
  by their numbers.
- When a relation is missing, the documents say that it is `is` for species, and `isDescribedBy` for
  transitions and interactions. The converter always uses `is`. The crate follows the documents.
- One cell can have several identifiers with commas between them. The crate gives one annotation for
  each. They have the same relation.
- The crate knows all relations of the *biology qualifiers* of BioModels that the documents list.
  Other relations have a warning.

## Identifiers and names

- An id in SBML has only letters, digits and `_`, and does not begin with a digit. The converter
  changes other ids. The crate keeps them, with a warning.
- Two species with the same id are an error, because a rule with this id has no clear meaning. The
  converter renames the second one.
- Several rows of *Transitions* can have the same id. In the official examples, all rows for one
  target share it. The crate has a warning only when the targets are different.
- A target, a source and a name in a rule can be the id of a species or its name. The documents do
  not say what happens when one species has an id that is the name of another one. The crate and the
  converter use the id first.
- When several species have the same name, the name means the first one. The next ones can be used
  with the names `Name_1`, `Name_2`, and so on, unless a species has this text as its id or name. The
  converter writes such names too, but it does not find them when it reads the file. The crate has a
  warning when a name is not unique.

## Rules

| Rule | Documents | Converter | This crate |
| --- | --- | --- | --- |
| `!A:2` | `A < 2` | `A < 2` | The negation of `A >= 2`, which is the same. |
| `!A >= 2` | A comparison binds more tightly than `!`. | An error. | The negation of `A >= 2`. |
| `(A) >= 2` | | An error. | The same as `A >= 2`. |
| `A:` | | The same as `A:1`. | An error. |
| `A >= B` | | An error. | An error. |
| `TRUE`, `True`, `true` | Only `TRUE`. | All forms. | These three forms. Writes `TRUE`. |
| `tRuE` | | A constant. | A name of a species. |
| `2` | "Fixed at that level". | True, like every number except `0`. | A constant with the text `2`. |
| `"A B"` | A name in quotes. | Removes the space and looks for `AB`. | The species with the name `A B`. |
| `A B` | | Removes the space and looks for `AB`. | An error. |
| `NF-kB` | Names with special characters need quotes. | Accepts it when a species has this name. | An error. |

The number `2` as a rule is not clear, because the column `Level` already has the level of the
target. The crate stores the number, and recommends to read it like the converter does.

Operators of the same kind can follow each other, as in `A & B & C`. The crate stores the operands
of `&` and `|` in one list, and groups the operands of `^` from the left.

When several rules for one target hold, the documents do not say which one is used. In SBML, the
first function term that holds gives the level. The official example for a species with three levels
has its rows in the order from the highest level. The crate sorts the terms of an update function in
this order. Terms with the same level keep the order of the rows.

A species without any transition has no update function. Its level does not change.

## CSV files

The documents do not define the CSV format. The crate reads files in UTF-8 with commas, with or
without a byte-order mark, and with all common line ends. A cell in quotes can have commas, line
breaks and doubled quotes. A cell where the closing quote is missing is an error. The written files
have the line end `\n`, and only the cells that need quotes have them.

## Excel workbooks

- The crate reads the stored values. It does not compute formulas, but Excel stores the last result
  of each formula.
- A cell with an error value, such as `#N/A`, contains this text.
- All cells are written as text, so Excel does not change ids that look like dates or numbers.
- Excel allows 31 characters in the name of a worksheet, and 32,767 characters in a cell. A model
  with longer texts can be written only as CSV files.
- A small file can contain a very large workbook. The crate stops with an error when the content is
  above a limit, which can be changed.

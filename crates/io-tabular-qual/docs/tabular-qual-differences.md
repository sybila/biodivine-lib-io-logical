# Differences between this implementation and the reference `tabularqual` 0.1.7

This document explains every difference the comparison between this crate and the
reference implementation of TabularQual (`tabularqual` 0.1.7, MIT licence, the package
installed by this run's `notes/setup.sh` into `/sandbox/notes/venv`) actually observed.
It is written for a reader who has never seen this workspace: the *reference* is the
Python package `tabularqual` (source readable at `reference/TabularQual`), *we* are this
Rust crate and the TabularQual converter of `biodivine-lib-io-logical`
(`tabular_qual::{to_logical, from_logical}`).

The two specification documents decide every conflict below:

- the TabularQual specification (`reference/TabularQual/doc/TabularQual_specification_v0.1.5.docx`),
- the rule grammar (`reference/TabularQual/doc/transition_rule_syntax.md`),
- and, where a TabularQual model becomes an SBML-qual document, the SBML-qual specification
  (`reference/sbml-qual-v1r1.pdf`).

Where the reference implementation and a specification disagree, we follow the
specification, and the disagreement is listed below with its citation. The
`SPEC-NOTES.md` next to this document holds the specification passages the conflict
entries quote.

## How to reproduce

The comparison is a test suite of `biodivine-lib-io-logical`
(`crates/io-logical/tests/tabular_qual_reference.rs`); it runs the reference as a
subprocess through `crates/io-tabular-qual/test-inputs/reference_spreadsheet.py`, which
imports the installed `tabularqual` package and prints a deterministic summary of what
the reference reads.

```sh
export RUSTUP_HOME=/opt/rustup CARGO_HOME=/opt/cargo PATH=/opt/cargo/bin:$PATH
cd biodivine/biodivine-lib-io-logical

# the three suites: the corpus loop (about fifteen minutes in release; the reference's
# CSV reader is slow on the corpus's deepest models), the crate's CSV examples, and
# the reference's own workbooks
BIODIVINE_CORPUS=/sandbox/reference/corpus TABULARQUAL_REQUIRE=1 \
  cargo test -p biodivine-lib-io-logical --features tabular-qual,xlsx --release \
  --test tabular_qual_reference -- --nocapture

# or just the examples and the workbooks (seconds)
TABULARQUAL_REQUIRE=1 \
  cargo test -p biodivine-lib-io-logical --features tabular-qual,xlsx --release \
  --test tabular_qual_reference -- --nocapture \
  the_examples the_reference_workbooks

# the harness by hand
/sandbox/notes/venv/bin/python3 crates/io-tabular-qual/test-inputs/reference_spreadsheet.py \
  read-csv <csv-directory>        # the reference's view of a CSV set
/sandbox/notes/venv/bin/python3 crates/io-tabular-qual/test-inputs/reference_spreadsheet.py \
  write-xlsx <csv-directory> <out.xlsx>   # the reference's writer
/sandbox/notes/venv/bin/python3 crates/io-tabular-qual/test-inputs/reference_spreadsheet.py \
  check-overflow <csv-directory>  # rules above Excel's cell limit (see entry 5)
/sandbox/notes/venv/bin/python3 crates/io-tabular-qual/test-inputs/reference_spreadsheet.py \
  check-truncation <csv-directory> <out.xlsx>   # the truncation, cell by cell (entry 5)
```

`TABULARQUAL_REQUIRE=1` turns the suite's "no interpreter imports `tabularqual`" skip
into a failure, so the gate proves execution; without it the suite skips with a printed
message (portability). `BIODIVINE_CORPUS` points at the corpus directory; without it the
corpus suite skips with a printed message.

## How the comparison works — function tables, never texts

Two files never decide a comparison. A rule's spelling is not its meaning: this crate's
printer writes `X` where a file may say `X >= 1`, parentheses come and go, and the
reference stores rules as text and parses them only when it exports SBML. Every
comparison therefore converts both ends to a logical model (`to_logical`) and compares
the **update functions** — the function tables — condition by condition, with the test
helper of `biodivine-lib-io-logical` (`functions_equal` for the corpus, and
`functions_preserved` in the test file for the examples, which also preserves species
whose update function the model leaves unknown). Row counts are compared per sheet as a
weaker, second signal.

The corpus direction (285 models) runs the full pipeline:

1. the corpus `.aeon` model is parsed and converted to a logical model (the original);
2. this crate's converter writes it as a TabularQual CSV set (`from_logical`, default
   options);
3. the reference reads that CSV set (`read-csv`); its row counts must equal ours;
4. this crate reads its own CSV set back (`read_path` → `to_logical`); the function
   tables must equal the original — this isolates our side;
5. this crate writes a workbook (`write_workbook_path`); the reference reads it
   (`read-xlsx`); its species count must equal ours;
6. the reference writes the model as a workbook (`write-xlsx`); we read the workbook
   (`read_workbook_path` → `to_logical`); the function tables must equal the original.

The example direction (the crate's seven CSV examples) runs steps 2–6. The workbook
direction (the four workbooks the reference wrote) runs both directions on each:
reference → us (we read it, convert it) → reference (the reference rewrites it with its
own writer, we read the result, the function tables are equal), and us → reference → us
(our export of the same model survives the reference).

## Result counts

| set | through the full loop | asserted alternative path | unexplained |
| --- | --- | --- | --- |
| corpus models (`^[0-9]{3}$` with a `model.aeon`, 285) | 273 | 12 (entry 5) | 0 |
| CSV examples of the crate (7) | 7 | 0 | 0 |
| reference workbooks (4) | 3 | 1 (entry 6) | 0 |

The 12 corpus models of entry 5 still ran steps 1–5 fully (the reference reads their CSV
sets; our own round trip preserves every function); only the reference's workbook step
is impossible for them, because the reference truncates their rules.

## 1. Overlapping terms: our export is disjoint, the reference's SBML export is not (T1)

**Observation.** A model whose terms overlap — the specification's own example defines
`Cro` by `3: CI < 1`, `2: CI < 2`, `1: CI < 3`, and all three rules hold when `CI = 0` —
is written by this crate's converter with the terms made disjoint: each condition is
conjoined with the negation of the earlier terms it can hold with, the level every state
selects is unchanged, and the report carries a `terms-made-disjoint` entry per rewritten
species. The reference's converter leaves overlapping rules unchanged all the way into
its SBML export.

**Deciding source.** The SBML-qual specification, section 3.6.6 ("Mathematical
interpretation of Transitions and FunctionTerms", page 15): *"The model must be fully
defined. Whatever the state of the system, one single value must apply (that of the
DefaultTerm or the resultLevel of a FunctionTerm). ... There must be no conflicting
terms: whenever multiple function terms apply (are true), their resultLevel must be the
same."* The three `Cro` rules violate this at `CI = 0`: two result levels apply at once.
(The TabularQual specification itself does not address overlap; the rule is imported
with the SBML-qual reading, and the reference's own SBML export then produces a document
its library cannot validate.)

**Which side we follow.** The specification: our export is disjoint
(`the_cro_example_converts_to_disjoint_terms_giving_levels_3_2_1_0` in
`crates/io-logical/tests/tabular_qual_convert.rs` pins the disjointed rule texts and the
levels 3, 2, 1, 0 at `CI = 0..3`). The spreadsheet files themselves are not the place of
this difference: the spreadsheet format stores rows as written, and both readers and both
spreadsheet writers preserve what they read. The difference appears where a TabularQual
model becomes SBML-qual, and there the specification decides.

## 2. Precedence of `!` against comparisons (T2)

**Observation.** The reference's expression parser applies `!` to a species before any
comparison, so it reads `!A >= 2` as a negated species with a trailing `>= 2` and refuses
the trailing tokens ("Unexpected trailing tokens"). We parse `!A >= 2` as `!(A >= 2)`.

**Deciding source.** The TabularQual specification, the paragraph after Table 6, puts
comparisons above `!`: the precedence is comparison, then `!`, then `&`, `^`, `|`. The
reference implementation contradicts the specification here.

**Which side we follow.** The specification (regression test `t2` in
`crates/io-tabular-qual/tests/traps.rs`). The difference never reaches the spreadsheet
loop below, because the reference's spreadsheet reader and writer do not parse rules at
all — they carry the text — so `!A >= 2` written by us passes through the reference
unchanged. It bites in two places: the reference's SBML export (it cannot export a model
whose rules we read from a file spelling `!A >= 2`), and the harness's canonical rule
form, which rewrites `!X >= N` to the grammar document's colon spelling `!X:N` (the same
condition, `X < N`) before handing it to the reference's parser.

## 3. Spaces: `A B` and spaces inside quoted names (T3)

**Observation.** The reference's tokenizer deletes every space before tokenizing, so
`A B` reads as the single name `AB`, and a quoted name loses its interior spaces
(`"NFκB complex"` becomes `NFκBcomplex`). We treat unquoted `A B` as an error and keep
the interior spaces of a quoted name exactly.

**Deciding source.** The specification says spaces are ignored "in parsing the
expression" (Table 5) but requires quoted names to keep their characters, and the grammar
document's own example `IKK & ! "NFκB complex"` only works if the quoted name keeps its
space. The reference implementation contradicts the specification on quoted names.

**Which side we follow.** The specification (regression tests `t3` in
`crates/io-tabular-qual/tests/traps.rs`). In the comparison this means: a file we write
quotes every name that is not a valid identifier, and the reference reads such a file
without complaint (its reader keeps the rule text); a file spelling `A B` unquoted is
refused by us with a diagnostic and silently misread by the reference.

## 4. Rule cells above 128 KiB: the reference's CSV reader refuses them

**Observation.** Python's `csv` module refuses fields above 131072 bytes by default, and
the reference does not raise the limit, so the reference's CSV reader fails with
`field larger than field limit (131072)` on six corpus models (079, 248, 253, 254, 255,
261 — their longest rules measure 395454, 1302345, 681761, 308556, 308556 and 251857
characters; the largest is model 248's 1302345). Our CSV form has no such limit.

**Deciding source.** Neither specification nor the reference's own code states the limit;
it is an artifact of the Python standard library the reference happens to use. It is a
limitation of the reference, not a semantic difference.

**Which side we follow.** There is nothing to follow: we impose no limit the format does
not have. The comparison harness raises `csv.field_size_limit` before reading so the
comparison can proceed past the reference's reading; the failure of the unmodified
reference is this entry.

## 5. Rules above Excel's cell limit: the reference truncates, we refuse

**Observation.** An Excel cell holds at most 32767 characters. For the twelve corpus
models whose rules exceed that (079, 146, 159, 248, 251, 253, 254, 255, 256, 261, 263,
285), the reference's workbook writer truncates every such rule to its first 32767
characters — silently: openpyxl does the truncation (`openpyxl/cell/cell.py`,
`value = value[:32767]`). The reference defines a check for the overflow
(`spreadsheet_writer.py::check_xlsx_rule_overflow`) and calls it on one path only: the
SBML→spreadsheet conversion (`convert_sbml_to_spreadsheet.py`) refuses to write a
workbook when rules overflow and falls back to CSV files instead, with a warning — so
that direction avoids truncation. The spreadsheet→workbook write path the comparison uses
(`write_spreadsheet`, reached from the harness's `write-xlsx`) never calls the check and
truncates silently. A
truncated rule is cut in half; its parentheses no longer balance; the workbook cannot be
read back at all. This crate's workbook writer refuses such a rule with an error
(`String exceeds Excel's limit of 32,767 characters.`) instead of writing a broken file,
and its CSV form has no limit.

**Deciding source.** The 32767-character cell limit is the workbook format's own (the
XLSX specification of ECMA-376); a file that violates it is not a valid workbook. The
reference's silent truncation produces a workbook that no reader can use — strictly
worse than an error.

**Which side we follow.** The format: we refuse rather than corrupt. The comparison
asserts the whole behaviour per model (test `corpus_models_round_trip_through_the_reference_implementation`):
the reference reads our CSV set and its view matches ours; our own round trip through the
CSV set preserves every function; the reference's workbook holds, for every rule above
the limit, a cell of exactly 32767 characters that is the first 32767 characters of our
rule (the harness's `check-truncation` command reads the cells with openpyxl directly —
see below — and the reference's own `check_xlsx_rule_overflow` reports the same rules
through `check-overflow`); our reader refuses the truncated workbook with
`expected-closing-parenthesis`; and our workbook writer fails on the model with
`String exceeds Excel's limit of 32,767 characters.` The twelve models are counted in
the "asserted alternative path" column of the result table, not in the full loop — the
reference cannot carry them through a workbook, and that is the difference, stated by the
reference's own behaviour.

Two further observations about the truncated workbooks, from the same run:

- The reference cannot read back the workbook it just wrote, for ten of the twelve
  models: its reader validates the species references inside a rule, and the truncation
  cuts one in half (`ValueError: Transition row 5 (rule reference 'v_'): Species
  reference 'v_' not found`). The two models whose truncated rule happens to end at a
  whole species reference pass this validation and fail later, in the reader of any
  consumer that parses the rule.
- The truncation check therefore reads the cells with openpyxl directly rather than
  through the reference's reader, which is why the harness has a `check-truncation`
  command; the reference's reader reports the truncated rule one character short of the
  cell (it strips trailing whitespace), which is a further sign that no reader can rely
  on what the reference's writer produced.

## 6. The reference's own multivalued example is internally inconsistent

**Observation.** `ToyExample_multivalue.xlsx` — one of the reference's own examples,
copied into `test-inputs/reference_xlsx/` — gives every species `MaxLevel` 1 in its
Species sheet while its Transitions sheet holds rules at levels 2 and 3 (the example was
made from the Boolean one and the maximum levels were never raised). The reference's
reader accepts the file without complaint. Our converter refuses it:
`[level-out-of-range] "B": the rules of B cannot be held: a term level 2 exceeds the
maximum level 1`, and likewise for `C` (level 2) and `E` (level 3). The test asserts the
refusal instead of comparing functions, and the workbook is excluded from the comparison
count (see the result table).

**Deciding source.** The format's own consistency rule: the `MaxLevel` of a species
bounds the levels its rules may assign (TabularQual specification, Table 2: the maximum
value of the node; and, once the model becomes SBML-qual, the SBML-qual rule
`qual-20414`: "No element of the ListOfFunctionTerms object may cause the level of a
QualitativeSpecies to exceed the value qual:maxLevel attribute", citing section 3.6.6 of
the SBML-qual specification). The reference's reader not checking this is a lenience, not
a permission.

**Which side we follow.** The format's consistency rule: we refuse the inconsistent
example with a positioned diagnostic. The reference's own multivalued examples that ARE
consistent (`ThieffryThomas1995_multivalue.xlsx`, `ToyExample_useName.xlsx`) go through
both loops like everything else.

## 7. Rule spelling: normalisations that change no function

**Observation.** Several differences the comparison saw are spelling only, and the
function-table comparison is exactly what makes them invisible:

- This crate's printer writes `X` for the condition `X >= 1` and `!X` for `!(X >= 1)`; a
  file (or the reference's view) may keep the comparison spelling. The two spellings denote
  the same condition for a Boolean species, and the reference's reader keeps whatever text
  it was given.
- The reference's SBML export writes a species negation `!A` as the MathML assertion
  `A = 0`, where ours writes `Not(A >= 1)`. Equal conditions, different spellings.
- Parenthesisation differs freely: we print the smallest parentheses, the reference's
  view parses to an abstract syntax tree, and both denote the same functions.

**Deciding source.** The grammar document admits both spellings of every condition it
describes (the colon notation `!X:N` is the same condition as `!(X >= N)`); nothing in
either specification fixes a canonical spelling inside the spreadsheet form, which stores
rules as text.

**Which side we follow.** Neither — there is nothing to decide. The comparison compares
function tables precisely so that these spellings cannot masquerade as differences; a
text comparison would have reported all of them.

## 8. Term order and the row order of the sheet

**Observation.** Both readers keep the rows of the Transitions sheet in file order. The
format's law is that the rows of one target are read back by descending level (the first
matching row wins, and the documentation intends the highest level to win); our converter
writes the rows in descending order and our reader presents the terms so, while the
reference's reader and writer carry the order they find. For every model of the
comparison both ends agreed because our export is in descending order and neither side
reorders anything else.

**Deciding source.** TabularQual specification §2.2.4 (the Transitions sheet) and the
reference's own documentation of the descending-row intent.

**Which side we follow.** The format's law. Our converter enforces it on export: a model
whose terms are not ordered by descending level is an error under the default options
(`terms-not-ordered`), or reordered and reported under the options that allow it
(`terms-reordered`).

## 9. Header spellings and unknown columns

**Observation.** The reference's own example `ToyExample_multivalue.xlsx` spells the
transition identifier column `Transition_ID`, while the reference's specification constant
(`spec.py`: `TRANSITION_ID = "Transitions_ID"`), its reader, its writer, our writer and
the CSV fixtures copied from the reference all spell it `Transitions_ID`. The
differently-spelled column is therefore an unknown column even to the reference's own
reader: the transition identifiers of that example are lost when the reference reads its
own file. We keep an unknown column as ignored content and write it back unchanged, so
nothing is lost on our side; neither side reads the column as transition data.

**Deciding source.** TabularQual specification §2.2.4 and the reference's own
`spec.py`: the identifier column of the Transitions sheet is `Transitions_ID`.

**Which side we follow.** The specification's spelling and column set, with unknown
content kept (the format law: nothing is dropped silently). No function difference arises.

## 10. The model identifier fallback

**Observation.** When a CSV set has no Model sheet, the reference's reader falls back to
the file name for the model identifier. Our export of a corpus model writes no Model
sheet (the `.aeon` source carries no model-level annotations), and the reference's summary
of our files accordingly shows `-`; the model identifier is metadata, not dynamics, and
the comparison does not depend on it.

**Deciding source.** TabularQual specification §2.2.1 (the Model sheet is optional).

**Which side we follow.** Neither affects the functions; the fallback is a property of the
file the reference happens to read, not of the model.

## 11. Species without rules (inputs)

**Observation.** This crate's converter writes an input species — one whose update
function the source leaves unknown — as a Species row with no Transitions row. The
reference's reader accepts such a species (verified on all 285 corpus models, which
between them carry hundreds of inputs), keeps it, and its writer writes it back; the
function tables of both ends agree. No difference was observed here; the entry records
the check, because the reference's documentation does not say whether a species without
rules is legal.

**Deciding source.** TabularQual specification §2.2.2/§2.2.4: the Species sheet defines
the species, the Transitions sheet the rules; nothing requires a species to have a rule.
The reference's own `ToyExample_multivalue.xlsx` includes such a species (its input `F`,
TNF-α, has no rule).

**Which side we follow.** Both agree; nothing to decide.

## 12. Differences on the SBML side (observed in the annotation comparison)

The comparison of the annotation mapping (this crate's converter → SBML → this crate,
tested in `crates/io-logical/tests/tabular_qual_convert.rs`) observed three differences
with the reference's SBML *export*, recorded here so the whole picture is in one place:

- **Per-row transition annotations.** The reference's SBML writer writes the annotations
  of the *first* transition of a species only; the annotations of the later rows of the
  same species are lost. Our writer keeps them (each transition row carries its own
  annotations). Deciding source: specification §2.2.4 maps the annotation columns of
  every row to the transition; we follow the specification.
- **The rules as note paragraphs.** The reference's SBML export writes the rules
  themselves as note paragraphs (`Level N: <rule>`) on the transition. This is the
  reference's way of keeping the rule text visible in SBML; it is additive metadata, and
  our export does not write it. No semantics depend on it.
- **The default term.** Both sides use default term level 0 where the format does not
  state one; no difference was observed, the entry records the agreement.

## 13. Annotation value normalisation (design decision, not an observed difference)

The reference's SBML writer normalises compact identifiers on the way out (ChEBI
capitalisation, slash to colon — `identifiers.py`). Our mapping keeps annotation values
exactly as written, so TabularQual → SBML → TabularQual is exact; the two normalisations
are recorded in `SPEC-NOTES.md` §11 and in this run's `decisions.md`. A model whose
identifiers are written in the reference's normalised form reads back identically in both
implementations; the difference would only show in the byte content of an SBML file, and
the comparison does not compare SBML text.
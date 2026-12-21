# TabularQual specification notes

This file extracts the parts of the TabularQual specification that this crate implements, with
their location in the specification document, so that later work on this format does not have to
re-derive them. The sources, in order of authority:

1. **Specification**: `reference/TabularQual/doc/TabularQual_specification_v0.1.5.docx`
   ("TabularQual Specification, Version 1 Release 1"). It is a Word document; the text below was
   extracted from `word/document.xml`. Section and table numbers are the document's own.
2. **Rule grammar**: `reference/TabularQual/doc/transition_rule_syntax.md` (shipped with the
   reference implementation).
3. **Reference implementation**: `reference/TabularQual` (MIT licence), version 0.1.7 — used only
   where it agrees with the specification; where it contradicts it, the specification wins and the
   conflict is recorded in `/sandbox/notes/decisions.md` (defects T2 and T3 below).

## 1. Sheets (specification §2.1, §2.2)

> "The spreadsheet consists of several tables (sheets), where each row represents a distinct model
> entity (species, transition, or interaction). ... At a minimum, two core tables are required to
> define a logical model, with the last two being optional: Species sheet ... Transitions sheet ...
> (Optional) Model sheet ... (Optional) Interactions sheet" (§2.1)

> "Additional sheets and columns may be included if needed, but they will not be considered as
> part of the standard nor be kept in the converted SBML-qual model. In the template, two
> additional sheets are provided: README sheet ... Appendix sheet ..." (§2.1)

> "The order of the tables can be changed, as long as the tab names and headers remain the same."
> (§2.2)

The four sheet types this crate knows: **Model**, **Species**, **Transitions**, **Interactions**.
The template's **README** and **Appendix** sheets are named by the specification but carry no
model content ("Both sheets are informational only and may be removed", §2.2.5); this crate keeps
them, and any other unknown sheet, as ignored content.

### CSV representation

The specification is file-format independent:

> "Implementations may use spreadsheet-based formats (e.g., XLSX), plain-text tabular formats
> (e.g., CSV), or other equivalent encodings." (§2)

The reference implementation distributes CSV sets as **file prefixes**: one file per sheet, named
`<prefix>_<Sheet>.csv` (e.g. `Faure2006_Species.csv`; see
`reference/TabularQual/examples/Faure2006/csv/`). The reference's CSV reader
(`tabularqual/spreadsheet_reader.py`, `_find_csv_file`, case-insensitive, with misspelling
variants) treats the prefix and the sheet name as the file identity.

## 2. Model sheet (specification §2.2.1, Table 1)

Key–value oriented: the reference reads it as rows whose first cell is a field name and second
cell is the value (`spreadsheet_reader.py`, `read_csv_to_model`: every row is data, there is no
header row for this sheet). Fields (Table 1):

| Field | Mapping | Definition (abridged) |
| --- | --- | --- |
| `Model_source` | bqmodel:is | URL or accession of the model or the spreadsheet itself |
| `Model_ID` | model.id | "must be a valid SBML SId (ASCII, no spaces)" |
| `Name` | model.name | descriptive label, any text |
| `Publication` | bqmodel:isDescribedBy | compact IDs |
| `Origin_publication` | bqmodel:isDerivedFrom | |
| `Origin_model` | bqmodel:isDerivedFrom | |
| `Taxon` | bqbiol:hasTaxon | |
| `Biological_process` | bqbiol:isVersionOf | |
| `Created` | dcterms:created | ISO-8601 |
| `Modified` | dcterms:modified | ISO-8601 |
| `Creator[1, 2, …]` | dcterms:creator | `[family name, given name, "organization", email]`; more creators add `Creator2`, `Creator3`, … |
| `Contributor[1, 2, …]` | dcterms:contributor | encoded like Creator |
| `Version` | model.notes | other versions of the model |
| `Notes[1, 2, …]` | model.notes | free text |
| `Comments` | (not exported) | "Informal comments NOT exported to SBML" |

> "Typically, there is only one entry per cell; if multiple entries are provided, they should be
> comma-separated." (§2.2)

Note: the reference's own CSV examples put the first `Model_source` row where a generic CSV reader
would consume it as a header (`examples/ToyExample_csv/ToyExample_Model.csv` first line is
`Model_source,link.to.the.model.com`); the reference's CSV reader itself reads every row as data
and keeps it. This crate also reads every row as data.

## 3. Species sheet (specification §2.2.2, Table 2)

> "Either Species_ID or Name is required for a valid SBML-qual model. When only one is provided,
> the other may be generated automatically; all other columns provide optional attributes or
> annotations." (§2.2.2)

| Field | Mapping | Definition (abridged) |
| --- | --- | --- |
| `Species_ID` | QualitativeSpecies.id | "must be a valid SBML SId (ASCII, no spaces)" |
| `Name` | QualitativeSpecies.name | descriptive label |
| `Relation[1, 2, …]` | bqbiol qualifiers | "Qualifier for identifier[1, 2, …], respectively; defaults to 'is'" |
| `Identifier[1, 2, …]` | | "Compact identifiers for Relation[1, 2, …], respectively" |
| `Compartment` | QualitativeSpecies.compartment.id | valid SBML SId |
| `Type` | (not exported) | "Choose from: Input, Internal, Output" |
| `Constant` | QualitativeSpecies.constant | "Choose from: True, False" |
| `InitialLevel` | QualitativeSpecies.initialLevel | "non-negative integer; cannot exceed MaxLevel if both are set" |
| `MaxLevel` | QualitativeSpecies.maxLevel | "non-negative integer; default '1' for Boolean models" |
| `Notes[1, 2, …]` | QualitativeSpecies.notes | free text |
| `Comments` | (not exported) | |

> "Names that do not conform to SId requirements (e.g., containing spaces or slashes) must be
> enclosed in double quotes when used." (§2.2.2, end)

## 4. Interactions sheet (specification §2.2.3, Table 3) — optional

> "It is an optional sheet and purely for annotating pair-wise relations between nodes, rather
> than the transitions as a whole." (§2.2.3)

| Field | Mapping | Definition |
| --- | --- | --- |
| `Target` | Transition.Output.id | "Must be an existing Species_ID" |
| `Source` | Transition.Input.id | "Must be an existing Species_ID" |
| `Sign` | Transition.Input.sign | "positive, negative, both (dual) or unknown" |
| `Relation[1, 2, …]` | bqbiol qualifiers | "defaults to 'isDescribedBy'" |
| `Identifier[1, 2, …]` | | compact identifiers |
| `Notes[1, 2, …]` | Transition.Input.notes | |
| `Comments` | (not exported) | |

## 5. Transitions sheet (specification §2.2.4, Table 4)

> "Only Target and Rule are required. Transition_ID and Name are optional and will be assigned a
> default value in the SBML model." (§2.2.4)

> "For Boolean models, each row in the Transitions sheet defines the logical rule (Transition)
> that governs one output species; multi-valued species can take multiple rows to define the rules
> for each activation Level." (§2.2.4)

| Field | Mapping | Definition |
| --- | --- | --- |
| `Transitions_ID` | Transition.id | optional, valid SBML SId |
| `Name` | Transition.name | descriptive label |
| `Target` | Transition.Output.id | "Must be an existing Species_ID" (names allowed, quoted if not SId-shaped) |
| `Level` | Transition.functionTerm.resultLevel | "non-negative integer; default '1' for Boolean models" |
| `Rule` | Transition.functionTerm.math | "Logical rules ... See Table 5" |
| `Relation[1, 2, …]` | bqbiol qualifiers | "defaults to 'isDescribedBy'" |
| `Identifier[1, 2, …]` | | compact identifiers |
| `Notes[1, 2, …]` | Transition.notes | |
| `Comments` | (not exported) | |

Multiple rows for the same target define one update function; the rule grammar document adds the
semantics:

> "Multiple rows for the same target with different Level values together define the multi-valued
> update function. During conversion to SBML-qual, these become separate `<functionTerm>`
> elements within a single `<transition>`, each with its own `resultLevel`." ... "The default
> (when no rule matches) is level 0." (`transition_rule_syntax.md`, "Multi-valued Models")

> "When the Level column is empty (or absent), the model is treated as Boolean." (same section)

Section 3.9 of the workspace plan orders the terms of an update function by **descending level**,
"which is what the documentation intends" — the examples of the grammar document list the levels
3, 2, 1 in that order. The model exposes each target's terms in descending level order; the sheet
itself keeps the file's row order (round trip).

## 6. Rule syntax (specification Table 5, Table 6; grammar document)

Operators (specification Table 5): `&` AND, `|` OR, `!` NOT, `^` XOR, `()` parentheses, `=`
equality, `TRUE`/`FALSE` ("equivalent to 0 and 1"), `0`/`1`/… ("Constant level assignment; forces
the target species to the given level"), double quotes ("Used to enclose Species Names with
special characters", e.g. `IKK & ! "NFκB complex"`), and:

> "`space` — Spaces will be ignored in parsing the expression" (Table 5)

Additional symbols for multi-valued rules (Table 6): `:` ("Used only in multi-valued models to
represent the threshold level of an input (equal to >=)", e.g. `A & B:2`), `=`, and `>`, `<`,
`>=`, `<=`.

### Precedence — the normative paragraph (after Table 6)

> "When parentheses are absent, operators bind in the following order (highest to lowest):
> comparison operators (>=, >, <=, <, =, !=), then NOT (!), AND (&), XOR (^), OR (|). Comparison
> expressions such as A >= 2 are treated as atomic terms before any logical operator is applied.
> All binary operators are left-associative, so a chain of the same operator groups left-to-right.
> For example, 'A & B | C' is equivalent to '(A & B) | C', and 'A | B | C' is equivalent to
> '(A | B) | C'."

The grammar document repeats it with worked examples: `!A & B` = `(!A) & B`; `A >= 2 & B` =
`(A >= 2) & B`; `A ^ B & C` = `A ^ (B & C)`; `A & B ^ C | D` = `((A & B) ^ C) | D`. So in
TabularQual `&` binds **tighter** than `^` (trap S1: the opposite holds in `.aeon`), and a
comparison binds tighter than `!` (defect T2 below).

### Colon notation (grammar document, "Compact Colon Notation")

> "Colon notation is shorthand: `A:N` always means `A >= N`, and `!A:N` always means `A < N`. All
> other logical operators (`&`, `|`, `^`, `!`, parentheses) work the same in both formats."

A bare species name in a rule means "active", i.e. level ≥ 1 (`A` ≡ `A >= 1` in the exported
MathML; the grammar document's table maps `A` → `A >= 1`, `!A` → `A < 1`). This crate keeps the
tree honest to the notation: a bare name is an identifier reference, `A:2` becomes the comparison
`A >= 2`, and `!A` stays a negation of the reference; the level semantics belong to the converter.

### Equality spelling

Table 6 lists `=` for equality; the grammar document lists "`=`、`==`" (`A == 2`). This crate
accepts both and prints the canonical `=` (a spelling of an equivalent operator, which the
round-trip law allows to be normalised).

## 7. Controlled vocabulary (specification §2.2, Appendix; reference `spec.py`)

> "Appendix – controlled vocabularies and allowed option lists referenced by Type, Constant,
> Relation, Sign." (§2.2.5)

The reference's lists (`tabularqual/spec.py`, matching the qualifier lists of specification §3
"Qualifiers"):

- `Type`: Input, Internal, Output (Table 2)
- `Constant`: True, False (Table 2)
- `Sign`: positive, negative, dual, unknown (Table 3)
- bqbiol relations: is, hasVersion, isVersionOf, isDescribedBy, hasPart, isPartOf, hasProperty,
  isPropertyOf, encodes, isEncodedBy, isHomologTo, occursIn, hasTaxon
- bqmodel relations: is, isDerivedFrom, isDescribedBy, isInstanceOf, hasInstance

The reference matches `Type`, `Sign` and `Relation` case-insensitively (`spec.py`,
`normalize_*`); this crate does the same, keeps the value as written, and warns
(`unknown-vocabulary-value`) about a value outside the lists instead of dropping it. The Appendix
sheet itself is kept as ignored content.

## 8. Identifiers (specification §3 "SBML identifiers (SId) and names")

> "It must start with a letter (A–Z, a–z) or underscore (_) ... It may contain only letters,
> digits (0–9), and underscores ... It does not allow spaces, slashes, or other special characters
> ... It uses plain ASCII characters (no Unicode)" (§3)

> "species names are allowed in Transitions - Target, Rule and Interactions - Target, Source,
> where names contain invalid symbols (e.g., \, (), or spaces) can be enclosed by double quotes
> (e.g., “NFκB protein”)" (§3)

A name may be used unquoted in a rule when it is SId-shaped; otherwise it must be quoted. This
crate resolves a rule reference by trying the species id first, then the species name (the
reference does the same, `spreadsheet_reader.py::_resolve_with_fallback`); a quoted reference
resolves by name.

## 9. Known conflicts between the reference implementation and the specification

- **T2 — precedence of `!` against comparisons.** The specification (paragraph after Table 6)
  puts comparison operators above `!`, so `!A >= 2` is `!(A >= 2)`. The reference implementation
  (`expr_parser.py::parse_factor`) parses `!` before any comparison: `!A >= 2` becomes a negated
  species reference with a trailing `>= 2`, which the reference rejects as "Unexpected trailing
  tokens". **This crate follows the specification** (regression test `t2`); see
  `/sandbox/notes/decisions.md`.
- **T3 — spaces.** The reference tokenizer deletes every space before tokenizing
  (`expr_parser.py::tokenize`: `s = expr.replace(" ", "")`), so `A B` reads as the name `AB`; and
  inside quoted names it drops the spaces the same way. The specification says spaces are ignored
  "in parsing the expression" (Table 5) but requires quoted names to keep their characters; the
  grammar document's example `IKK & ! "NFκB complex"` (Table 5) only works if the quoted name
  keeps its space. **This crate follows the specification**: unquoted `A B` is an error, and a
  quoted name keeps its interior spaces exactly (regression test `t3`); see
  `/sandbox/notes/decisions.md`.
- **T1 — overlapping terms**: the reference writes overlapping rules to SBML
  unchanged, which violates the SBML-qual specification (section 3.6.6: "There must be no
  conflicting terms: whenever multiple function terms apply (are true), their resultLevel
  must be the same."); this workspace exports disjoint terms. The full comparison against
  the reference implementation — every observed difference, its deciding source, and the
  two size limits the reference imposes on rule cells (the 131072-byte CSV field limit of
  its reader, and Excel's 32767-character cell limit that its writer truncates silently) —
  is `docs/tabular-qual-differences.md` of this crate.
## 10. The XLSX workbook form

The specification is file-format independent (§2: "Implementations may use spreadsheet-based
formats (e.g., XLSX), plain-text tabular formats (e.g., CSV), or other equivalent encodings"),
and the reference implementation distributes its examples as workbooks
(`reference/TabularQual/examples/*.xlsx`). The facts the workbook form adds, from the reference
implementation (read-only, MIT) and the workbooks themselves:

- **Sheet names.** The reference reads a workbook by its exact sheet names (`spec.py`:
  `SHEET_MODEL = "Model"`, `SHEET_SPECIES = "Species"`, `SHEET_TRANSITIONS = "Transitions"`,
  `SHEET_INTERACTIONS = "Interactions"`, optional); there is no file-prefix convention inside a
  workbook. This crate matches the same four names (case-insensitively, as in the CSV file names);
  any other worksheet is ignored content.
- **Cell types.** A workbook cell is not text. The reference's own examples mix types: levels are
  stored as the numbers `0.0`/`1.0` (`ToyExample.xlsx`), `Constant` as a boolean cell, ids and
  rules as strings; the `useName` variant stores the levels as integers and `Constant` as the
  string `False`. The reference's reader converts with `str(...)`/`int(...)`/`_to_bool`
  (`spreadsheet_reader.py`), which accepts every mix. This crate fixes one canonical text per
  kind of cell (the crate documentation and `src/xlsx.rs` list it) and converts the worksheet to
  the CSV text of its sheet, so both readers see text.
- **Empty rows and cells.** The template workbooks declare dimensions far beyond their content
  (`ToyExample.xlsx`: `A1:Z1002` for a six-row sheet); spreadsheet applications do not store
  empty cells, and a row ends at its last non-empty cell. The conversion therefore ends every row
  at its last non-empty cell and drops empty rows — the two normalisations the workbook form
  makes; everything else (order, unknown sheets/columns/rows, quoting, multi-line cells) survives.
- **The reference's writer** (`spreadsheet_writer.py`) writes the sheets with openpyxl: the four
  sheet names above, one header row, levels as integers, rules as text resolved to species names
  when `use_name=False` (the default), identifiers compacted to `identifiers.org` URLs, and the
  `Transition_ID` spelling in some examples (a header the format does not define — kept as an
  unknown column here, as everywhere else). Its own XLSX and CSV examples of the same model have
  drifted (the `ToyExample` pair differs in the Model sheet fields, the `Comments` column and
  case); the workbooks copied into `test-inputs/reference_xlsx/` are read by this crate as
  fixtures, not compared with the CSV sets.
- **The reference's parser and the canonical spellings.** The reference stores rules as text and
  parses them only at SBML export (`expr_parser.py`). Its parser applies `!` to the species first
  and then refuses a trailing comparison (defect T2), so it cannot read the
  specification-correct spelling `!X >= N` that this crate prints; the grammar document's colon
  spelling `!X:N` (which means `X < N`) is the same condition and parses. The comparison harness
  (`test-inputs/reference_spreadsheet.py`) rewrites `!X >= N` to `!X:N` for the reference's parser
  and compares the resulting ASTs; the rewrite is recorded in `/sandbox/notes/decisions.md`.

## 11. The SBML annotation mapping (RDF)

The specification maps the annotation columns of the sheets to the RDF annotations of the
SBML-qual export (§2.2.1 Table 1, §2.2.2 Table 2, §2.2.3 Table 3, §2.2.4 Table 4 — the "Mapping"
column; the qualifier lists in §7). The reference implementation (`tabularqual` 0.1.7, MIT) writes
that mapping with libsbml's `CVTerm` and `ModelHistory`; its serializer fixes the exact RDF that
every consumer of the format sees. The table below is the extraction both sources agree on, taken
from the specification's mapping column and from the reference's writer
(`tabularqual/sbml_writer.py`: `_add_annotations`, `_add_model_annotations`, `_add_model_history`,
`_relation_to_predicate`, `identifiers.py`) and reader (`tabularqual/sbml_reader.py`:
`_parse_rdf_annotation`, `_parse_annotations_to_list`, `_parse_person_string`), verified by running
the reference writer and reading its output.

### Namespaces (the reference writer declares these on every `rdf:RDF` it writes)

| prefix | URI |
| --- | --- |
| `rdf` | `http://www.w3.org/1999/02/22-rdf-syntax-ns#` |
| `bqbiol` | `http://biomodels.net/biology-qualifiers/` |
| `bqmodel` | `http://biomodels.net/model-qualifiers/` |
| `dcterms` | `http://purl.org/dc/terms/` |
| `vCard` | `http://www.w3.org/2001/vcard-rdf/3.0#` |

The reference also declares `vCard4` (`http://www.w3.org/2006/vcard/ns#`) and never uses it; the
reader accepts `dc:` (`http://purl.org/dc/elements/1.1/`) spellings of the creator/contributor and
date elements and normalises them to `dcterms:`.

### Shape of an element annotation

```xml
<annotation>
  <rdf:RDF ...namespaces...>
    <rdf:Description rdf:about="#metaid_...">
      <bqbiol:is>
        <rdf:Bag>
          <rdf:li rdf:resource="https://identifiers.org/go:0008150"/>
        </rdf:Bag>
      </bqbiol:is>
    </rdf:Description>
  </rdf:RDF>
</annotation>
```

The subject of the `rdf:Description` is the `metaid` of the annotated element (libsbml assigns
`metaid_N` in document order). Qualifier elements are `bqbiol:<name>` or `bqmodel:<name>`; each
holds an `rdf:Bag` of `rdf:li rdf:resource="URL"` — one `li` per resource, so a spreadsheet cell
with comma-separated identifiers becomes one element with several resources.

### Model-sheet fields → RDF (specification §2.2.1 Table 1, reference `_add_model_annotations`)

| Model field | RDF | qualifier vocabulary |
| --- | --- | --- |
| `Model_source` | `bqmodel:is` | model qualifiers |
| `Publication` | `bqmodel:isDescribedBy` | model qualifiers |
| `Origin_publication`, `Origin_model` | `bqmodel:isDerivedFrom` | model qualifiers |
| `Taxon` | `bqbiol:hasTaxon` | biological qualifiers |
| `Biological_process` | `bqbiol:isVersionOf` | biological qualifiers |
| `Creator[1, 2, …]` | `dcterms:creator` | vCard persons (below) |
| `Contributor[1, 2, …]` | `dcterms:contributor` | vCard persons |
| `Created` | `dcterms:created` | `dcterms:W3CDTF` child, ISO-8601 |
| `Modified` | `dcterms:modified` | `dcterms:W3CDTF` child, ISO-8601 |
| `Notes[1, 2, …]`, `Version` | the model's XHTML `notes` | free text (the reference writes `Version: <v>` as a note paragraph) |
| `Comments` | (not exported) | |

Model qualifiers (`spec.py: RELATIONS_BQMODEL`): `is`, `isDerivedFrom`, `isDescribedBy`,
`isInstanceOf`, `hasInstance`. Biological qualifiers (`RELATIONS_BQBIOL`): `is`, `hasVersion`,
`isVersionOf`, `isDescribedBy`, `hasPart`, `isPartOf`, `hasProperty`, `isPropertyOf`, `encodes`,
`isEncodedBy`, `isHomologTo`, `occursIn`, `hasTaxon`. A qualifier outside the list is written by
the reference as `bqmodel:is`/`bqbiol:is` with a warning (the reference's
`_relation_to_predicate` fallback); the specification's Appendix names the lists above.

### A person (creator or contributor)

The spreadsheet cell holds `[family name, given name, "organization", email]` — comma-separated,
the organization in double quotes so that it may hold commas (the reference's
`_parse_person_string` splits on commas outside quotes and drops the quotes). In RDF it is one
`rdf:li rdf:parseType="Resource"` of the `rdf:Bag`:

```xml
<rdf:li rdf:parseType="Resource">
  <vCard:N rdf:parseType="Resource">
    <vCard:Family>Pastva</vCard:Family>
    <vCard:Given>Samuel</vCard:Given>
  </vCard:N>
  <vCard:EMAIL>sam@example.org</vCard:EMAIL>
  <vCard:ORG rdf:parseType="Resource">
    <vCard:Orgname>Inria</vCard:Orgname>
  </vCard:ORG>
</rdf:li>
```

(`vCard:EMAIL` and `vCard:ORG` are omitted when the cell has no email/organization.)

### Compact identifiers → `identifiers.org` URLs (reference `identifiers.py`)

A compact identifier (`go:0008150`, `ncbigene/7132`, `CHEBI:35305`, a bare word, or already a URL)
becomes a resource URL: values that start with `http://`, `https://`, `ftp://` or `urn:` are kept
as they are; anything else is wrapped as `https://identifiers.org/<value>`. The reverse reads the
path of an `identifiers.org`/`www.identifiers.org` URL back as the compact identifier and keeps
every other value. The reference additionally normalises ChEBI to the canonical CURIE
(`chebi:35305` → `CHEBI:35305`) and replaces the first `/` of a slash-form identifier with `:`
(`ncbigene/7132` → `ncbigene:7132`); both are rewrites of the value the source holds. The
workspace mapping keeps the value exactly (the round trip must be exact and a conversion never
rewrites silently); the conflict with the reference is recorded in the run's `decisions.md`.

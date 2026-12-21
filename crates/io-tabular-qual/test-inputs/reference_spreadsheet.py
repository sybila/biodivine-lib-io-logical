#!/usr/bin/env python3
"""Run the reference implementation of TabularQual over a model, for the comparison tests of
`biodivine-lib-io-tabular-qual`.

This script is the other half of the interoperation test: it imports the installed reference
package (`tabularqual`, MIT licence, version 0.1.7 — see `reference/TabularQual/LICENSE`) and
prints a deterministic summary of what the reference reads, so that the Rust side can compare two
reads token for token. It contains no logic of its own beyond reading, normalising whitespace and
printing.

Commands:

    reference_spreadsheet.py read-xlsx <workbook.xlsx>
        Read the workbook with the reference and print its summary (see below).

    reference_spreadsheet.py read-csv <csv-directory>
        Read the CSV set of the directory with the reference and print its summary.

    reference_spreadsheet.py write-xlsx <csv-directory> <out.xlsx>
        Read the CSV set and write it as a workbook with the reference writer.

    reference_spreadsheet.py check-overflow <csv-directory>
        Read the CSV set and print one `OVERFLOW` line per rule longer than Excel's cell
        limit, using the reference's own `check_xlsx_rule_overflow` (the reference calls it
        only on its SBML->spreadsheet path, where it falls back to CSV; its
        spreadsheet->workbook writer truncates such cells silently, see the crate's
        `docs/tabular-qual-differences.md`).

    reference_spreadsheet.py write-xlsx-from-xlsx <in.xlsx> <out.xlsx>
        Read a workbook with the reference and write it back with the reference writer.

    reference_spreadsheet.py check-truncation <csv-directory> <out.xlsx>
        Compare the rule cells of a reference-written workbook with the rules of the CSV
        set it was written from, reading the cells with openpyxl directly: the reference's
        own reader refuses the truncated rules, which is the point of the check. Prints
        one `TRUNCATED` line per CSV rule above Excel's cell limit, with the CSV length,
        the cell length and whether the cell is the first 32767 characters of the rule.

    reference_spreadsheet.py rule-lengths <path>
        Read a workbook or a CSV set with the reference and print one `RULELEN` line per
        transition with the length of the rule the reference holds. Used to show that the
        reference's writer truncates rules above Excel's cell limit (see
        `docs/tabular-qual-differences.md`).

The summary is the model as the reference holds it, in the reference's own order:

    MODEL\t<model id>
    SPECIES\t<id>\t<name>\t<type>\t<constant>\t<initial level>\t<max level>
    TRANSITION\t<target>\t<level>\t<rule>
    INTERACTION\t<source>\t<target>\t<sign>

Empty fields print as `-`. Runs of whitespace inside a rule collapse to one space, so that the
two reader paths of the reference (which differ in trivia) are compared on their content. The
reference resolves species ids to names while reading; the summary shows the result, which is the
same for both paths over the same model. A rule prints as the repr of the AST the
reference's own expression parser builds from it — two spellings of the same expression
(parentheses, `=` vs `==`, the colon notation) then compare equal — or as its raw text when that
parser refuses the rule (the reference stores rules as text and parses only at SBML export).

Exit status: 0 on success; 1 with a message on `stderr` when the reference refuses the input.
"""

import csv
import re
import sys


def norm(text):
    return re.sub(r"\s+", " ", str(text)).strip()


def canon_rule(rule, ids):
    """The rule as the reference's own parser sees it: the repr of its AST.

    Two spellings of the same expression (parentheses, `=` vs `==`, the colon notation) give the
    same AST, which is the comparison this suite needs: our writer prints rules with the smallest
    number of parentheses, which is a different spelling of the same rule. When the reference's
    parser refuses the rule (the reference stores rules as text and parses only at SBML export),
    the canonical form is `-` and the raw text carries the comparison.

    One rewrite is applied before giving up: `!X >= N` is `!(X >= N)`, which the grammar document
    spells `!X:N` and which means `X < N` — the reference's parser applies `!` to the species
    first and then refuses the trailing comparison (defect T2 of the comparison documentation),
    so it cannot read the specification-correct spelling our writer prints. The rewrite gives the
    reference's parser the colon spelling of the same condition.
    """
    from tabularqual import expr_parser

    # The reference's parser is slow on very large rules (tens of seconds per attempt on the
    # corpus's deepest models) and the canonical form is only needed where the two files are
    # compared as texts; above this size the raw text carries the comparison.
    text = norm(rule)
    if len(text) > 65536:
        return text
    for candidate in (rule, _t2_colon_spelling(rule)):
        try:
            return repr(expr_parser.parse(candidate, ids))
        except Exception:
            continue
    return "-"


_T2_RE = re.compile(r"^!(\S+)\s*>=\s*(\d+)$")


def _t2_colon_spelling(rule):
    """`!X >= N` as `!X:N`, the colon spelling of the same condition (see `canon_rule`)."""
    text = norm(rule)
    match = _T2_RE.match(text)
    if match:
        return "!{}:{}".format(match.group(1), match.group(2))
    return text


def field(value):
    if value is None:
        return "-"
    text = norm(value)
    return text if text else "-"


def summarize(model, has_model_sheet):
    # The model id falls back to the file name when there is no Model sheet; that fallback is a
    # property of the file the reference happens to read, not of the model, so the summary shows
    # the id of the Model sheet and `-` when the model has none.
    model_id = field(getattr(model.model, "model_id", None)) if has_model_sheet else "-"
    lines = ["MODEL\t{}".format(model_id)]
    for species in model.species.values():
        lines.append(
            "SPECIES\t{}\t{}\t{}\t{}\t{}\t{}".format(
                field(species.species_id),
                field(species.name),
                field(getattr(species, "type", None)),
                field(getattr(species, "constant", None)),
                field(getattr(species, "initial_level", None)),
                field(getattr(species, "max_level", None)),
            )
        )
    for transition in model.transitions:
        ids = set(model.species.keys()) | {
            getattr(s, "name", None) for s in model.species.values()
        }
        ids.discard(None)
        # The canonical form when the reference's parser takes the rule (two spellings of the
        # same expression then compare equal); the raw text otherwise.
        canon = canon_rule(transition.rule, ids)
        rule = canon if canon != "-" else norm(transition.rule)
        lines.append(
            "TRANSITION\t{}\t{}\t{}".format(
                field(transition.target),
                field(transition.level),
                rule,
            )
        )
    for interaction in model.interactions:
        lines.append(
            "INTERACTION\t{}\t{}\t{}".format(
                field(interaction.source),
                field(interaction.target),
                field(getattr(interaction, "sign", None)),
            )
        )
    return "\n".join(lines)


def _raise_csv_field_limit():
    """Raise Python's csv field-size limit so the reference can read large rule cells.

    The csv module refuses fields above 131072 bytes by default and the reference does not
    raise the limit, so its reader fails on rule cells above that size (six corpus models;
    see `docs/tabular-qual-differences.md`). The harness raises the limit so the comparison
    proceeds past the reference's reading; the failure of the unmodified reference remains
    a documented difference.
    """
    csv.field_size_limit(min(sys.maxsize, 2**31 - 1))


def read_xlsx(path):
    from openpyxl import load_workbook

    from tabularqual import spec
    from tabularqual.spreadsheet_reader import read_spreadsheet_to_model

    sheetnames = load_workbook(filename=path, read_only=True).sheetnames
    model, _warnings = read_spreadsheet_to_model(path)
    return model, spec.SHEET_MODEL in sheetnames


def read_csv(directory):
    _raise_csv_field_limit()
    from tabularqual.spreadsheet_reader import detect_csv_input, read_csv_to_model

    is_csv, files, _warnings = detect_csv_input(directory)
    if not is_csv:
        raise ValueError("{} does not hold a CSV set".format(directory))
    model, _warnings = read_csv_to_model(files)
    return model, "Model" in files


def write_xlsx(csv_directory, output):
    _raise_csv_field_limit()
    from tabularqual.spreadsheet_writer import write_spreadsheet

    model, _has_model = read_csv(csv_directory)
    _output, warnings = write_spreadsheet(model, output)
    for warning in warnings:
        print("warning: {}".format(warning), file=sys.stderr)


def check_overflow(csv_directory):
    from tabularqual.spreadsheet_writer import check_xlsx_rule_overflow

    model, _has_model = read_csv(csv_directory)
    for transition_id, target, length in check_xlsx_rule_overflow(model):
        print(
            "OVERFLOW\t{}\t{}\t{}".format(
                field(transition_id), field(target), length
            )
        )


def write_xlsx_from_xlsx(input_path, output):
    from tabularqual.spreadsheet_writer import write_spreadsheet

    model, _has_model = read_xlsx(input_path)
    _output, warnings = write_spreadsheet(model, output)
    for warning in warnings:
        print("warning: {}".format(warning), file=sys.stderr)


def rule_lengths(path):
    if str(path).lower().endswith(".xlsx"):
        model, _has_model = read_xlsx(path)
    else:
        model, _has_model = read_csv(path)
    for transition in model.transitions:
        print("RULELEN\t{}\t{}".format(field(transition.target), len(str(transition.rule))))


def check_truncation(csv_directory, xlsx_path):
    from openpyxl import load_workbook

    _raise_csv_field_limit()
    from tabularqual.spreadsheet_reader import detect_csv_input

    is_csv, files, _warnings = detect_csv_input(csv_directory)
    if not is_csv:
        raise ValueError("{} does not hold a CSV set".format(csv_directory))
    with open(files["Transitions"], "r", newline="", encoding="utf-8-sig") as handle:
        reader = csv.reader(handle)
        header = next(reader)
        target = header.index("Target")
        rule = header.index("Rule")
        csv_rules = [
            (row[target], row[rule]) for row in reader if len(row) > max(target, rule)
        ]

    worksheet = load_workbook(filename=xlsx_path, read_only=True)["Transitions"]
    rows = list(worksheet.iter_rows(values_only=True))
    header = [str(cell) if cell is not None else "" for cell in rows[0]]
    target = header.index("Target")
    rule = header.index("Rule")
    sheet_rules = [
        (str(row[target]) if row[target] is not None else "", row[rule])
        for row in rows[1:]
        if len(row) > max(target, rule)
    ]
    if len(csv_rules) != len(sheet_rules):
        print("ROWCOUNT\t{}\t{}".format(len(csv_rules), len(sheet_rules)))
    for (csv_target, csv_rule), (_sheet_target, sheet_rule) in zip(
        csv_rules, sheet_rules
    ):
        cell = str(sheet_rule) if sheet_rule is not None else ""
        if len(csv_rule) > 32767:
            print(
                "TRUNCATED\t{}\t{}\t{}\t{}".format(
                    csv_target,
                    len(csv_rule),
                    len(cell),
                    cell == csv_rule[:32767],
                )
            )


def main(argv):
    if len(argv) < 3:
        print(__doc__, file=sys.stderr)
        return 1
    command, *rest = argv[1:]
    try:
        if command == "read-xlsx":
            model, has_model = read_xlsx(rest[0])
            print(summarize(model, has_model))
        elif command == "read-csv":
            model, has_model = read_csv(rest[0])
            print(summarize(model, has_model))
        elif command == "write-xlsx":
            write_xlsx(rest[0], rest[1])
        elif command == "check-overflow":
            check_overflow(rest[0])
        elif command == "write-xlsx-from-xlsx":
            write_xlsx_from_xlsx(rest[0], rest[1])
        elif command == "rule-lengths":
            rule_lengths(rest[0])
        elif command == "check-truncation":
            check_truncation(rest[0], rest[1])
        else:
            print("unknown command {}".format(command), file=sys.stderr)
            return 1
    except Exception as error:  # the reference raises plain exceptions
        print("{}: {}".format(type(error).__name__, error), file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
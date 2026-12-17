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


def read_xlsx(path):
    from openpyxl import load_workbook

    from tabularqual import spec
    from tabularqual.spreadsheet_reader import read_spreadsheet_to_model

    sheetnames = load_workbook(filename=path, read_only=True).sheetnames
    model, _warnings = read_spreadsheet_to_model(path)
    return model, spec.SHEET_MODEL in sheetnames


def read_csv(directory):
    from tabularqual.spreadsheet_reader import detect_csv_input, read_csv_to_model

    is_csv, files, _warnings = detect_csv_input(directory)
    if not is_csv:
        raise ValueError("{} does not hold a CSV set".format(directory))
    model, _warnings = read_csv_to_model(files)
    return model, "Model" in files


def write_xlsx(csv_directory, output):
    from tabularqual.spreadsheet_writer import write_spreadsheet

    model, _has_model = read_csv(csv_directory)
    write_spreadsheet(model, output)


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
        else:
            print("unknown command {}".format(command), file=sys.stderr)
            return 1
    except Exception as error:  # the reference raises plain exceptions
        print("{}: {}".format(type(error).__name__, error), file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
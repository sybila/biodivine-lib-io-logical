#!/usr/bin/env python3
"""The token rules of the BooleanNet reference lexer, reproduced without `ply`.

This script is the comparison half of the lexer test of `biodivine-lib-io-booleannet`: it prints
the token stream of a BooleanNet file in the same shape as the Rust lexer, so that the two can be
compared token for token. It does NOT import `ply` (which is not installed) and does not import
the reference package; it reproduces the token specification of
`/sandbox/reference/booleannet/booleannet/tokenizer.py` verbatim, with the source lines cited.

Token rules, from `tokenizer.py` (line numbers of that file):

- `literals = '=*,'` (line 14) — characters that produce a token of their own when no rule
  matches. `=`, `*` and `,` are already tokens (`t_EQUAL`, `t_ASSIGN`, `t_COMMA`), and the master
  regex tries the named rules before the literals, so a literal never fires; no other character
  is a literal, and any other unknown character makes `t_error` raise (line 69).
- `t_ID` (lines 35-41): `[a-zA-Z_\+\-][a-zA-Z_0-9\+\-]*`, then the `reserved` map (lines 22-28)
  renames `and` -> AND, `or` -> OR, `not` -> NOT, `True`/`False`/`Random` -> STATE.
- `t_LABEL` (lines 42-46): `[0-9][0-9]*:` — the reference converts the value to `int`, but the
  raw text is what the Rust side can compare, so the text (colon included) is printed.
- `t_NUMBER` (lines 47-53): `[\+-]*\d+\.?\d*` — the reference converts to `float`; again the raw
  text is printed. Note that because the identifier rule is tried first (see the order below),
  the `[\+-]*` prefix is unreachable: `-5` and `+-2` are identifiers.
- `t_LPAREN`, `t_RPAREN`, `t_ASSIGN` (`*`), `t_EQUAL` (`=`), `t_COMMA` (lines 55-59).
- `t_ignore = ' \t'` (line 61) and `t_ignore_COMMENT = r'\#.*'` (line 62).
- `t_newline` (lines 64-66) counts newlines; the reference tokenizes one line at a time
  (`tokenize_line`, lines 74-84), so this script does too.

Rule order. `ply` builds one master regex: string rules first, then the function rules in the
order they are defined in the file. The function rules of `tokenizer.py` are defined in the
order `t_ID` (line 35), `t_LABEL` (line 42), `t_NUMBER` (line 47), so at every position the
identifier is tried before the label and the number. Two consequences, both visible in the
reference's own doctest (the docstring of `test`): `1:` is one LABEL (not NUMBER `1` plus an error), and
`-5` is one ID (not a negative NUMBER). The single-character string rules (`(`, `)`, `*`, `=`,
`,`) cannot collide with the identifier class, so their position in the order does not matter.

Line filtering. `tokenize_text` (lines 87-89) runs `util.split` (`util.py`, lines 55-59), which
strips every line, drops the empty ones, and drops the lines that start with `#` (comments never
reach the lexer). This script applies the same filter, and prints one output line per surviving
input line.

Output format. One line per surviving input line:

    <1-based line number in the file>\t<TAB-separated tokens>\t<error flag>

where each token is `TYPE=TEXT` (TYPE as the reference spells it: LABEL, ID, STATE, AND, OR,
NOT, NUMBER, LPAREN, RPAREN, ASSIGN, EQUAL, COMMA; TEXT is the raw matched text, which never
contains whitespace or `=`) and the error flag is 1 when the line contains a character that
starts no token (the reference's `t_error` raises `BooleanError`; the tokens printed for that
line are the ones before the offending character).

Usage: `python3 tokenizer_reference.py <file>` — prints the token streams; exit 0.
"""

import re
import sys

# t_ID, line 35: r"[a-zA-Z_\+\-][a-zA-Z_0-9\+\-]*"
ID_RE = re.compile(r"[a-zA-Z_\+\-][a-zA-Z_0-9\+\-]*")
# the reserved map, lines 22-28
RESERVED = {
    "and": "AND",
    "or": "OR",
    "not": "NOT",
    "True": "STATE",
    "False": "STATE",
    "Random": "STATE",
}
# t_LABEL, line 42: "[0-9][0-9]*:"
LABEL_RE = re.compile(r"[0-9][0-9]*:")
# t_NUMBER, line 47: r"[\+-]*\d+\.?\d*"
NUMBER_RE = re.compile(r"[\+-]*\d+\.?\d*")
# t_LPAREN .. t_COMMA, lines 55-59
SINGLE = {"(": "LPAREN", ")": "RPAREN", "*": "ASSIGN", "=": "EQUAL", ",": "COMMA"}


def lex_line(line):
    """Tokenizes one stripped line; returns (tokens, error_flag).

    `tokens` is a list of (TYPE, TEXT); when `error_flag` is 1 it holds the tokens before the
    offending character (the reference raises at the first unknown character).
    """
    tokens = []
    i = 0
    n = len(line)
    while i < n:
        c = line[i]
        # t_ignore = ' \t' (line 61)
        if c in " \t":
            i += 1
            continue
        # t_ignore_COMMENT = r'\#.*' (line 62): the rest of the line is a comment.
        if c == "#":
            break
        # t_ID first (see the module docstring on rule order).
        m = ID_RE.match(line, i)
        if m:
            tokens.append((RESERVED.get(m.group(), "ID"), m.group()))
            i = m.end()
            continue
        # t_LABEL, then t_NUMBER.
        m = LABEL_RE.match(line, i)
        if m:
            tokens.append(("LABEL", m.group()))
            i = m.end()
            continue
        m = NUMBER_RE.match(line, i)
        if m:
            tokens.append(("NUMBER", m.group()))
            i = m.end()
            continue
        # The single-character tokens.
        if c in SINGLE:
            tokens.append((SINGLE[c], c))
            i += 1
            continue
        # t_error (line 69): the reference raises BooleanError here.
        return tokens, 1
    return tokens, 0


def main(path):
    with open(path, encoding="utf-8", newline="") as handle:
        text = handle.read()
    # The Rust side removes a leading byte-order mark (defect D2 of the task document); the
    # reference lexer would report it as an unknown character. The comparison normalises it away
    # on both sides, which is an intentional, recorded difference.
    if text.startswith("\ufeff"):
        text = text[1:]
    out = []
    for number, raw in enumerate(text.splitlines(), start=1):
        # util.split (util.py lines 55-59): strip, drop empty, drop lines starting with '#'.
        line = raw.strip()
        if not line or line.startswith("#"):
            continue
        tokens, error = lex_line(line)
        rendered = " ".join(f"{kind}={text}" for kind, text in tokens)
        out.append(f"{number}\t{rendered}\t{error}")
    print("\n".join(out))
    return 0


if __name__ == "__main__":
    if len(sys.argv) != 2:
        print(f"usage: {sys.argv[0]} <file>", file=sys.stderr)
        sys.exit(2)
    sys.exit(main(sys.argv[1]))
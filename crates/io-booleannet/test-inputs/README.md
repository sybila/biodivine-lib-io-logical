# Test inputs of `biodivine-lib-io-booleannet`

Every file here is small and hand-written, or derived from reference material; its origin and
licence situation is recorded below. Corpus models are never committed.

| file | origin |
| --- | --- |
| `edge_cases/rules.txt` | The example text of the `__main__` block of `/sandbox/reference/booleannet/booleannet/tokenizer.py` (the lines `A = B = C = False`, `D = True`, `1: A* = B`, `2: B* = A and B`, `C* = not C`, `D* = A`), with blank lines added. The reference copy is workspace material; the BooleanNet package is distributed under its own licence. |
| `edge_cases/comments.txt` | Hand-written: whole-line, trailing, empty and indented comments, exercising `t_ignore_COMMENT` of the reference lexer. Not a copy of any real model. |
| `edge_cases/names.txt` | Names with `+` and `-` (`Ca2+c`, `H+ATPase`, `IL-2`) in the shape used by the BooleanNet test models of `biodivine-lib-param-bn` (the ABA, Bb and LGL models), written here by hand; plus names that start with a reserved word (`andy`, `Truthy`, `Randomly`) and names that start with `+`, `-` and `_`. |
| `edge_cases/numbers.txt` | The line `F = (1, 2, 3)` is from the doctest of `tokenizer.py` (the `test` function); the other lines are hand-written numbers (`1`, `12.`, `12.5`, `+-2`, `007`) exercising `t_NUMBER` and the identifier-before-number rule order. |
| `edge_cases/bad_lines.txt` | Hand-written lines that are not statements: the three shapes of the defect report about ignored non-rule lines (`this is not a rule`, `B* A`, `C = = maybe`), an unknown character (`!`), an unclosed parenthesis, and a stray comma. |
| `edge_cases/unicode.txt` | Hand-written: non-ASCII characters that start no token (`é`, `β`), so both lexers must report them. |
| `edge_cases/bom.txt` | Hand-written: a leading byte-order mark before a valid model. The reference lexer reports the mark as an unknown character; the Rust lexer removes it (the format reader of this workspace removes a byte-order mark before every file). The comparison script removes it on both sides, which is the recorded intentional difference. |
| `edge_cases/empty_lines.txt` | Hand-written: empty, space-only and tab-only lines around one rule. |
| `edge_cases/labels.txt` | Hand-written rank labels: `1:`, `10:`, `007:`, a label alone on a line (`12:`), and a label on an initial-value statement (`5: E = True`). |
| `edge_cases/initials.txt` | The chained initial statement `A = B = C = False` is from the `__main__` block of `tokenizer.py`; `E = Random`, `G = H` and `I = J and K` are hand-written initial-value shapes. |
| `edge_cases/star_forms.txt` | The spacing variants of the update marker (`A* =`, `B*=`, `C *  =   False`, `D*=`, `E*=False`) in the shape of the `test_parse_booleannet_alternative_syntax` test of `biodivine-lib-param-bn`, written here by hand. |

## Comparing the lexer with the reference implementation

`tokenizer_reference.py` reproduces the token rules of
`/sandbox/reference/booleannet/booleannet/tokenizer.py` without importing it (the reference needs
the `ply` package, which is not installed and may not be installed). Its header cites the source
lines of every rule. To run the comparison by hand:

```sh
python3 test-inputs/tokenizer_reference.py <file>
```

prints one line per surviving input line: the 1-based line number, the tokens as `TYPE=TEXT`
pairs (the `TYPE` names of the reference: `LABEL`, `ID`, `STATE`, `AND`, `OR`, `NOT`, `NUMBER`,
`LPAREN`, `RPAREN`, `ASSIGN`, `EQUAL`, `COMMA`), and an error flag that is 1 when the line
contains a character that starts no token.

The Rust side does the same in the unit tests of `src/lexer.rs`:

- `the_lexer_agrees_with_the_reference_tokenizer_on_the_edge_cases` compares every file of
  `edge_cases/` — it runs always, and needs only `python3`;
- `the_lexer_agrees_with_the_reference_tokenizer_on_the_corpus` compares every
  `model.booleannet.txt` of the corpus when `BIODIVINE_CORPUS` points at the corpus directory
  (for example `/sandbox/reference/corpus`), and reports itself as skipped when the variable is
  unset — a skipped run is not a passed run:

```sh
BIODIVINE_CORPUS=/sandbox/reference/corpus cargo test -p biodivine-lib-io-booleannet --lib the_lexer_agrees
```
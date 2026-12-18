# The semantics of GINsim rules

This document states how a GINsim model gives meaning to its update rules, and why. It is written
for a reader who has never seen the format: every rule below is followed by the evidence in the
models of the reference corpus (`biodivine-boolean-models`, the 86 GINsim archives under
`ginsim/`), and every claim that rests on a decision rather than on the files says so.

The method throughout: **GINsim's own SBML exports are the source of truth.** Forty-nine of the
corpus directories hold `source.multivalued.sbml`, the SBML-qual document GINsim writes for the
same model. Where the two agree, the reading follows the export; where a model's export disagrees
with its graph, the disagreement is examined model by model and recorded below. The comparison is
functional, never textual: a function read from a `.ginml` graph equals the function of the
export's transition when the two select the same level in every state of the variables they
mention. The crate's corpus test runs exactly this comparison over all 86 models; the counts it
asserts are the counts quoted here.

## 1. The two encodings of an update function

A variable (a GINsim *node*) carries its update behaviour in one or both of two encodings, both
kept by the model:

- **expression rules** — the `<value>` elements of the node. Each element holds a level (`val`)
  and one or more `<exp>` expressions; the expressions are Boolean formulas over *references*.
- **parameter entries** — the `<parameter>` elements of the node. Each entry holds a level (`val`)
  and an `idActiveInteractions` attribute: a space-separated list of *interactions* — references
  to the incoming edges of the node.

Sixty-three corpus models hold expression rules, forty-nine hold parameter entries, and twenty-six
hold both (the counts overlap: a model counts in both groups when some node of it holds both).
Fifty of the 86 models are multi-valued (some node has `maxvalue` above 1).

A variable may also carry **neither**: 375 corpus variables do, 330 of them inputs (`input="true"`).
Such a variable has no update function to read; the crate reports `no-update-rule` for it. A
variable whose only rule content is a `basevalue` attribute does carry a function — the implicit
entry of section 6.3 — and 15 corpus variables hold nothing but a base value; their exports equal
that entry (section 6.3).

## 2. Reading an expression

The expressions of the corpus use exactly this vocabulary (measured over all 2,230 `<value>`
elements): identifiers, the operators `!` (negation, binds tightest), `&` (conjunction) and `|`
(disjunction, binds loosest), and parentheses. There are no constants, no comparison operators, no
function calls and no other characters. An identifier is a variable name: it starts with a letter
or an underscore and continues with letters, digits, underscores, hyphens and colons — the corpus
holds names such as `Bub2-Bfa1` and `SLP-76`, and a colon is part of an identifier exactly when it
is followed by digits (section 3). The nesting limit of the shared expression parser (1,000) is
far above anything the corpus holds (the deepest expression nests 5 parentheses); a chain of `&`
or `|` is not nesting and is limited only by the input, and the parser, the printer and the trees
are iterative, so a chain of a hundred thousand operators is safe.

## 3. What a reference means: the edge semantics

This is the heart of the format, and the place where a natural reading goes wrong.

**A level written after a colon refers to an edge, not to a threshold.** In particular, `A:1` does
*not* mean `A >= 1`. A reference resolves against the edges that go from its source to the
variable whose rule contains it.

### 3.1 A reference with a colon: `X:k`

`X:k` names an edge from `X` to the variable being defined — but only an edge that carries an
*explicit* `minvalue` attribute equal to `k` names an edge. The format default of a missing
`minvalue` (1) does not name one. Two cases:

- **An edge names the level.** When exactly one edge from `X` to the variable carries an explicit
  `minvalue` of `k`, the reference holds when the level of `X` is between that edge's `minvalue`
  and its `maxvalue` (unbounded above when the edge carries no `maxvalue`).
- **Otherwise it is a level reference.** When no such edge exists, `X:k` holds exactly when the
  level of `X` is `k`.

The evidence, all from the corpus and all confirmed against the exports:

- **Model 146, `SeparaseEsp1` → `PP2ACdc55`.** `SeparaseEsp1` (max level 2) has two edges to
  `PP2ACdc55`: edge `SeparaseEsp1:PP2ACdc55:1` with `minvalue="1" maxvalue="1"` (it acts exactly
  at level 1) and edge `SeparaseEsp1:PP2ACdc55:2` with `minvalue="2"` and no `maxvalue` (it acts
  at level 2 and more). The rule of `PP2ACdc55` is `!SeparaseEsp1 | (SeparaseEsp1:1 &
  SecurinPds1)` for level 2 and its negation for level 1. At `SeparaseEsp1 = 2`, `SeparaseEsp1:1`
  is **false** — the first edge does not act there — and the export of the `PP2ACdc55` transition
  agrees: it selects level 1 at (`SecurinPds1 = 1`, `SeparaseEsp1 = 2`), a state the threshold
  reading `SeparaseEsp1 >= 1` cannot give (it would select level 2 there). The crate's test
  `test_s3_a_level_after_a_colon_names_an_edge_not_a_threshold` holds this structure on a
  hand-written fixture and asserts the evaluation.
- **Model 146, `Net1:1` in the rule of `Sic1`.** `Net1` (max level 3) has edges `Net1:Sic1:1`
  (`minvalue="1" maxvalue="2"`) and `Net1:Sic1:2` (`minvalue="3"`). The export writes the
  condition of `Net1:1` as `Net1 >= 1 and Net1 <= 2` — the interval of the edge, not the equality
  `Net1 == 1` and not the threshold `Net1 >= 1`. And `Net1:3` — no edge carries the suffix 3, but
  one carries an explicit `minvalue="3"` — no edge carries the suffix 3. The export's function
  for `Sic1` equals the disjunction of the six expressions under the interval reading of both
  references, over every one of the 24,576 states of the variables they mention.
- **Model 146, `Cdc20:2` in the rule of `Clb2`.** The edges `Clb2` receives from `Cdc20` are
  `Cdc20:Clb2:1` (`minvalue="2" maxvalue="2"`) and `Cdc20:Clb2:2` (`minvalue="3"`). The reference
  `Cdc20:2` names the edge whose *explicit* `minvalue` is 2 — `Cdc20:Clb2:1`, the interval
  `[2, 2]` — not the edge whose id ends in `:2`. The export of the `Clb2` transition confirms it
  over every state. (This is why the rule is "explicit `minvalue`", not "edge id suffix": the two
  coincide in most of the corpus but not here.)
- **Model 073, `Spi1:1` and `Spi1:2` in the rule of `Egr2`.** `Spi1` (max level 2) has a single
  edge to `Egr2`, `Spi1:Egr2`, with **no** `minvalue` attribute. Neither `Spi1:1` nor `Spi1:2`
  names an edge (no explicit `minvalue`), so both are level references: the export of `Egr2`
  writes `Spi1 == 1` and `Spi1 == 2` — not `Spi1 >= 1`.

### 3.2 A reference without a colon: `X`

`X` holds when the level of `X` is at least the **lowest level at which `X` regulates the
variable being defined**: the smallest effective `minvalue` among the edges from `X` to it, and 1
when `X` has no edge to it. The effective `minvalue` of an edge is its explicit `minvalue`, or —
when it carries no `minvalue` but carries `effects` — the lowest level its effects name; an edge
with neither carries the format default of 1.

- **Model 146, bare `Clb2` in the rule of `Sic1`.** `Clb2` (max level 3) regulates `Sic1` only
  through `Clb2:Sic1:1` (`minvalue="2" maxvalue="2"`) and `Clb2:Sic1:2` (`minvalue="3"`). The
  export reads the bare `Clb2` as `Clb2 >= 2`, not `Clb2 >= 1`: a level 1 of `Clb2` does not
  regulate `Sic1` at all, and the export treats the bare reference as inactive there. The same
  model's bare `Clb5` (edges from `minvalue="2"`) reads as `Clb5 >= 2`.
- **Model 167, bare `Bap` in the rule of `Bin`.** The single edge `Bap:Bin` carries no `minvalue`
  and effects at levels 2 and 3 (`effects="2:positive 3:positive"`). Both exports of the model —
  the multivalued SBML of `source.biomodels.sbml` and the booleanised `source.booleanized.sbml` —
  read the bare `Bap` as `Bap >= 2`, the lowest effect level, and not as `Bap >= 1`. Every other
  model of the corpus holds effects edges whose effects start at level 1, where the two readings
  coincide; model 167 is the one that tells them apart, and its exports are the evidence. (The
  activation of an edge in a parameter entry keeps the explicit range, `minvalue` to `maxvalue`,
  with the default of 1: no corpus model holds a parameter table over an edge whose effects start
  above level 1, so the exports decide the reference alone.)

A reference to a variable the graph does not define is the diagnostic `unknown-variable`; a colon
reference that matches more than one edge is `ambiguous-edge-reference`. Both fail the reading of
the variable's function; nothing is silently guessed.

## 4. Several expressions of one level are a disjunction

A `<value>` element may hold more than one `<exp>`; 56 levels of the corpus do so (in 20 models).
The level is selected when **any** of its expressions holds: the expressions are a disjunction.
The evidence is functional — every level that holds several expressions equals the export's
condition only under the disjunctive reading — and structural: the crate builds the condition of
such a level as an `Or` with one child per expression, and the corpus test asserts both.

The largest levels hold six expressions (five levels of the corpus do: two in model 146 — `Sic1`
among them — two in model 159 and one in model 082). `Sic1`'s export is one function term that
equals the disjunction of all six over every state.

## 5. Terms, their order, and the default level

The `<value>` elements of a variable become the terms of its update function, ordered by
**descending level**: the highest level whose condition holds is the selected level, and the
**default level is 0** when no condition holds. (The document order of the `<value>` elements of
every corpus model is already descending, so the two orders coincide; the function table sorts by
level anyway, stably, and never by the order of a hash container.)

A `<value val="0">` element — 19 of them, in 7 models — selects level 0 when its condition holds;
since the default is 0 as well, such a term never changes the selected level, and the function
table keeps it as written.

## 6. Parameter entries: the exhaustive reading

A parameter entry `(val, I)` — the level `val` and the list `I` of interactions — selects its
level under three rules, each with corpus evidence:

### 6.1 An interaction resolves to an edge or to a level

- an interaction that is the id of an edge names that edge;
- an interaction `source:target:level` with no edge of that id is a **level reference**: it holds
  exactly when the source is at `level` (section 3.1's fallback, and the same reason — GINsim
  writes `:level` suffixes in parameter tables where the graph holds a single unsuffixed edge);
- an interaction `source:target` names the one edge between them; more than one makes it
  `ambiguous-edge-reference`, and an interaction that matches nothing is
  `unresolvable-interaction`.

The evidence for the level reference is model 152's `mCa`: one edge `cCa:mCa` (no `minvalue`, no
id suffix), entries naming `cCa:mCa:1` and `cCa:mCa:2`, and an export that reads them as
`cCa == 1` and `cCa == 2`. And model 152's `cTR`, whose entries mix level references and the real
edge `cTRX:cTR`: the export gives level 1 at `cNADPH_NADP == 1`, at `cNADPH_NADP == 2` with
`cTRX <= 1`, and level 2 at `cNADPH_NADP == 2` with `cTRX == 2` — exactly the exhaustive reading
of section 6.2.

### 6.2 An entry is active when the edges it names act and the edges it does not name do not

An entry `(val, I)` is **active** in a state when:

- every edge (or level reference) in `I` holds, and
- **every incoming edge of the variable that `I` does not name does not hold** — an edge acts
  when the level of its source is between its `minvalue` and its `maxvalue`; "does not hold" is
  the complement. A level reference covers every edge from its source.

The table of a variable describes which interactions are active at each level; an interaction the
table does not list is absent, and an interaction that acts while the table leaves it out
contradicts every entry.

The evidence is model 152's `SHP2`, whose table is small enough to check by hand. `SHP2` has four
incoming edges (`TCR`, `CD28`, `cROS`, and its own self-edge) and five entries, all selecting
level 1: the empty entry, `{SHP2}`, `{CD28}`, `{CD28, SHP2}`, `{TCR, SHP2}`. Under the exhaustive
reading the union of the five entries is exactly the export's condition:

```
level 1  ⟺  cROS = 0  and  ( TCR = 0  or  (TCR = 1 and CD28 = 0 and SHP2 = 1) )
```

— including the states where `CD28` and `SHP2` are both 1 (the entry `{CD28, SHP2}`) and the
state where nothing acts (the empty entry). A non-exhaustive reading (only the named edges must
act) would make the empty entry select level 1 in every state, which the export contradicts.

The exhaustive reading is confirmed over the whole corpus: all 282 variables that hold parameter
entries alone and have an export equal their export's transition under it (the corpus test),
including the models whose tables are auto-generated combinations of hundreds of entries (model
152's `mROS`, model 151's metabolism nodes).

### 6.3 The base value is an implicit entry, and the level is the maximum active value

- A node with a `basevalue` attribute carries an implicit entry `(basevalue, ∅)`: the base value
  is selected when **no** incoming edge acts. (No corpus node combines a `basevalue` with an
  explicit empty entry, so the two readings coincide everywhere; the implicit entry is the one
  the exports show.) The evidence is model 197's `Dpp_1` (`basevalue="1"`): at the state where
  nothing acts (`CiA = CiR = En = 0`) none of its four entries is active — every entry names at
  least one acting edge — yet the export selects level 1 there: the base value supplies it. And
  `Smo_1` (`basevalue="2"`) selects level 2 where nothing acts, while the states where an edge
  acts but no entry is (`Ptc_1 = 1`, `Hh_1 = 0`) select level 0, as the default says.
- The implicit entry is the node's function even when the node carries **no** explicit entry at
  all: 15 corpus variables hold nothing but a base value — model 158's `N`, 189's `TrpE`, 192's
  `Ci1` to `Ci6`, 197's `CiR_1` to `CiR_4`, 096's `EGF` and 097's `Ap` and `Ap2` — and every
  export of them equals the implicit entry. Model 158's `N` (`basevalue="1"`, incoming edges
  `CI`→`N` at level 1 and `Cro`→`N` at level 2) is exported as level 1 exactly when `CI = 0` and
  `Cro <= 1`, the state in which neither edge acts; model 192's `Ci1` is exported as level 1
  exactly when its single incoming edge is inactive. The crate reads these as the function of
  their implicit entry, not as `no-update-rule`.
- The level of the variable is the **maximum `val` among the active entries** (equivalently: the
  first term in descending order that holds); the default is 0 when no entry is active. An entry
  with `val="0"` (model 162's `Brk`) can never raise the level above 0.

## 7. A variable with both encodings: the level-wise maximum

Twenty-six models hold variables that carry both encodings. The question the corpus asks is which
one GINsim applies. The answer the exports give, over all 134 such variables that have an export:

**The export computes the level-wise maximum of the two functions** — in every state, the level
the export selects is the larger of the level the expression rules select and the level the
parameter table selects.

The breakdown, per model (the corpus test asserts it):

| model | variables with both encodings | what the export does |
| --- | --- | --- |
| 146 | 30 | 29 variables: the two encodings agree exactly. `Swe1`: the exception below. |
| 147 | 9 | agree exactly |
| 151 | 4 (`mdH`, `cCa`, `cTRX`, `ETC`) | neither source alone equals the export; their maximum does, in every state |
| 155 | 38 | agree exactly |
| 159 | 25 | agree exactly |
| 162 | 1 (`Brk`) | the expression rules equal the export; the maximum does too (the table never exceeds them) |
| 164 | 10 | agree exactly |
| 176 | 1 (`PI3KAkt_MK`) | neither source alone; their maximum does |
| 179 | 1 (`FA`) | the expression rules equal the export; the maximum does too |
| 180 | 8 | agree exactly |
| 186 | 6 | agree exactly |
| 190 | 1 (`ERBB3`) | neither source alone; their maximum does |

The four variables of model 151 are the clearest evidence: for `mdH`, the expression rules give
level 2 at (`ETC = 1`, `ATPSyn = 0`) and level 1 at (`ETC = 1`, `ATPSyn = 1`), and level 0 at
(`ETC = 0`, `ATPSyn = 0`); the parameter table holds a single empty entry selecting level 1 when
nothing acts. The export selects level 1 at (`ETC = 0`, `ATPSyn = 0`) — a state the expression
rules leave at 0 — and level 2 at (`ETC = 1`, `ATPSyn = 0`), which the table never selects. No
single source gives the export's function; the maximum does, in every state of every one of the
four variables. Model 179's `FA` is the mirror image: its table has no level-1 entry at all, the
expression rules do, and the export selects level 1 exactly where the expression rules do.

**The one exception: model 146's `Swe1`.** Its export equals the parameter table's function
exactly, over all 64 states, and differs from the expression rules' function in 12 states — at
(`MBF_SBF = 1`, `Sic1 = 1`, `Hsl1 = 0`, `Cdc6 = 0`, any `Clb2`), for instance, the expression
rule for level 2 (`MBF_SBF & !(Hsl1 | (Clb2 & !(Sic1 | Cdc6)))`) holds while the export selects
level 0. No reading of the expression — no reference semantics, no term order — gives the export
there: the export simply ignores the expression rules of this variable. The graph and the export
disagree about `Swe1`, and the corpus documents such disagreements (its issue 57 records that
GINsim's exports can hide or contradict the graph); the export was evidently written when this
variable carried the parameter table alone, or the graph was edited afterwards. The crate keeps
both functions apart (`expression_update_function`, `parameter_update_function`) so a conversion
can report the variable either way, and the corpus test pins the exception: the parameter function
equals the export there, and the merged function does not.

The remaining ten both-encoding models (014, 026, 031, 045, 080, 081, 082, 083, 104, 167) hold no
export, so the corpus cannot show what GINsim does with them; the maximum rule applies to them as
the rule the evidence establishes, and nothing in their graphs contradicts it.

**What the crate builds.** `update_function` returns the merged function: the terms of the
expression rules and the terms of the parameter entries (including the implicit base-value entry),
ordered by descending level — expression terms before parameter terms at equal level — with the
default 0. The first term whose condition holds selects the level; that is the level-wise maximum
of the two source functions. `expression_update_function` and `parameter_update_function` read
the two encodings apart, for a conversion that wants to report a variable like `Swe1` as it is.

## 8. Inputs and variables without rules

An input variable (`input="true"`) has no dynamics; the corpus holds three inputs that carry a
rule anyway — model 027's `Nemo` (an expression), model 162's `Gbb` (a bare parameter entry) and
model 176's `TPO` (a single empty `<exp>`, the only empty expression in the corpus). A conversion
should treat an input as an input and never read its function; the crate's functions read whatever
rule the file holds, and an empty expression fails to parse (the shared parser reports it), which
is the honest outcome for a rule that says nothing.

A variable with neither encoding fails with `no-update-rule` (375 corpus variables, 330 of them
inputs).

## 9. Translating the conditions into another model

The conditions the crate builds are deliberately kept in the smallest vocabulary that expresses
them, so a converter needs no further investigation:

- a leaf is a comparison of one variable's level with one fixed level, with `>=`, `<=` or `==`;
- the Boolean structure is `And`, `Or`, `Not` (and the constants `True`, `False`);
- an edge condition is baked in at build time: edge `e` of variable `x` acts at level `L` exactly
  when `minvalue(e) <= L <= maxvalue(e)`, and the condition of `e` is the pair of comparisons
  `x >= minvalue(e)` and `x <= maxvalue(e)` (the upper comparison is left out when `e` has no
  `maxvalue`); its complement — "e does not act" — is `x <= minvalue(e) - 1` or
  `x >= maxvalue(e) + 1`, the parts that exist;
- a level reference `x == k` is one comparison; a bare reference is `x >= m`.

Every leaf is therefore a comparison `variable op level` over a variable identifier and a `u32`
level, and every internal node maps directly onto the Boolean structure of the target vocabulary.
Nothing in a built function table falls outside this vocabulary; a rule the crate cannot read at
all fails with a diagnostic (section 10) rather than producing a partial table.

Variable identifiers are the graph's node ids as written. Note that GINsim's SBML export does not
always keep them: it replaces the characters an SBML identifier does not allow with underscores
(`Bub2-Bfa1` becomes `Bub2_Bfa1` in 17 corpus variables), and it renames two variables of model
195 (`CTLA4_out` → `CTLA4_output`, `PDCD1_out` → `PDCD1_output`, hand-checked against the files).
A conversion to SBML-family formats must apply the export's spelling rules of its own.

## 10. The diagnostics of the reading

The functions that read the rules fail with every problem they meet, in the order they meet them
(never only the first):

| code | meaning |
| --- | --- |
| `unknown-variable` | a reference (or an interaction) names a variable the graph does not define |
| `ambiguous-edge-reference` | a reference or an interaction matches more than one edge |
| `invalid-reference` | a reference is malformed: a colon with no level, or a level too large |
| `unexpected-constant` | an expression holds a number; the expressions of the format have none |
| `unresolvable-interaction` | an interaction matches neither an edge id nor a pair of variables |
| `no-update-rule` | the variable carries neither encoding |

The spans of the diagnostics that come from inside an expression name a position in the text of
that expression (the expressions are kept as text by the model, so the position is relative to
the `<exp>` attribute).

## 11. Reproducing the evidence

The corpus test `the_function_tables_match_ginsims_own_exports` of this crate
(`BIODIVINE_CORPUS=<corpus> cargo test -p biodivine-lib-io-ginsim --release`) runs the comparison
this document is based on: for every model with an export, for every variable that carries a rule
and is not an input, the function read from the graph equals the function of the export's
transition over every state of the variables the two mention (the largest state space in the
corpus is 18,432 states), the merged function of a both-encoding variable equals the level-wise
maximum of the two sources in every state, and the exception of model 146's `Swe1` holds as
stated. It also asserts the corpus counts quoted above (86 models, 63/49/26 encodings, 56
multi-expression levels, the three inputs with rules, the two renames, the one exception).
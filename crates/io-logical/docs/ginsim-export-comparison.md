# The GINsim models against GINsim's own SBML exports

This document records the comparison of the GINsim models of the reference corpus
(`biodivine-boolean-models`, the archives under `ginsim/`) with the SBML documents GINsim itself
exported for them, and what the crate's converters do with the result. It is written for a
reader who has never seen the format: every claim below is either a command this repository runs
(`BIODIVINE_CORPUS=<corpus> GINSIM_REQUIRE=1 cargo test -p biodivine-lib-io-logical --features
ginsim,sbml --release --test ginsim_corpus -- --nocapture`) or an examination of the files it
names, and every examination is reproduced with the evidence it rests on.

The corpus documentation records that GINsim's exports can hide logical errors of a model (its
issue 57), so the rule followed throughout is: when a `.ginml` graph and an export disagree, the
model is examined by hand — the rule text, the parameter table, the edges, the SBML's own
transitions and formulas — before either side is blamed. The examinations are sections 4 and 5.

## 1. What is compared

| comparison | models | what must hold |
| --- | --- | --- |
| (a) the multivalued export | the 49 directories that hold `source.multivalued.sbml` beside the `.zginml` | every variable's function table equals the export's transition over every state of the variables the two mention — or the difference is the one section 4 records |
| (b) the booleanised export | the 50 directories that hold `source.booleanized.sbml` (the 49 of (a) plus model 167, which holds no multivalued export) | the Boolean encoding of the model (`LogicalModel::boolean_encoding`, one level at a time) equals the export under the unary-state constraint of section 5 |

Both comparisons run in `crates/io-logical/tests/ginsim_corpus.rs`, in release, on a thread with
a large stack; `scripts/verify.sh` runs them with `GINSIM_REQUIRE=1`, so a self-skipped run fails
the gate.

## 2. The export's spelling rules for species ids

The export does not always keep the node ids of the graph. The rules below are derived from the
files — the test `the_exports_agree_with_the_ginsim_function_tables` computes them for every
model's variable-id set and asserts that the result is exactly the export's species set, in all
49 models; an id the rules do not explain fails the test.

1. **Sanitisation.** Every character an SBML identifier does not allow becomes an underscore.
   The corpus holds hyphens in 17 node ids, and every one is exported with the hyphen replaced:
   `Bub2-Bfa1` becomes `Bub2_Bfa1` (models 146, 147, 159); model 178's twelve ids
   (`AP-1`, `C-Jun`, `c-Fos`, `Elk-1`, `FceRI-IgE`, `FceRI-IgE-P`, `FcgRIIB-P`, `GRB2-SOS`,
   `NF-kB`, `RasGAP-Dok1`, `SHIP-1`, `SLP-76`); model 188's `b-cat_p`, `b-cat_c`. Nineteen ids
   in all are renamed by this rule and no other character occurs in any node id of the corpus.
2. **The `_out` rename.** A species whose id ends in `_out`, and whose prefix without the suffix
   is also a species id, is exported with `_output` instead. GINsim names each species'
   transition `tr_<species>` and its output element `tr_<species>_out`, and element ids must be
   unique: the transition of `CTLA4_out` would carry exactly the id of the output element of
   `CTLA4`'s transition. Model 195 holds both `CTLA4` and `CTLA4_out` (and `PDCD1` and
   `PDCD1_out`), and the export renames the two: `CTLA4_output`, `PDCD1_output`. The rename was
   hand-checked against the files (the format crate's semantics test records it: the export's
   transitions of the two species carry exactly the rules the graph holds). No other model of the
   corpus holds an `_out` id.

The mapping is injective on every model (the test asserts it), and the renamed model's variable
names are asserted to be exactly the export's species.

## 3. The shapes where the graph gives a variable no rule

A node can carry no update rule at all: no `<value>` element, no `<parameter>` element, no
`basevalue`. (A `basevalue` alone *is* a rule — the implicit entry of the semantics document of
the format crate, section 6.3 — and the twelve corpus variables that hold nothing but a base
value and have an export (158's `N`, 189's `TrpE`, 192's `Ci1`–`Ci6`, 197's `CiR_1`–`CiR_4`) are
compared like any other variable and equal their export.) 45 corpus variables hold no rule of
any kind; 330 more carry the `input="true"` flag.

The common model holds no function for such a variable (`to_logical` reports
`missing-update-rule` for a regular one and treats an input as an input), while the export writes
a transition for every node. The test asserts the export's shape for each of them, and reads the
two as the spellings of "no dynamics", which is what they are:

- **An input-flagged node** (`input="true"`): the export writes either no transition at all (the
  common reading of a species no transition assigns: its level never changes — the carry-over,
  which is what the encoding of an input is) or the identity function of its own level (the
  export of the input-flagged nodes of models 157, 175, 178, 181, 182, 183 and 196, whose
  species carry `constant="false"`: term `k` holds exactly at level `k`). The test accepts both.
- **A regular node without a rule**: the export writes a transition with no function terms — the
  level 0 in every state. Models 169 and 170 (`Kni`), 172 (`Kr`, `Hb`), 195 (`DUSP5`, `INPP5D`,
  `Th2`, `i_cAMP`, `f_PTPRJ` and the nineteen further `f_*` variables) hold such nodes; 027
  (`CK1alpha`), 073 (`Cebpa_ER`), 154 (`IL18`, `IFNb`, `IL12`) and 175 (`Panda`,
  `Admp2_Trans`) hold them too. The test accepts level 0 in every state, or nothing.

This is a convention, and it is recorded as one: neither side defines a dynamics for these
variables, and the comparison is exact for every variable that does. The examination behind it:
GINsim's simulation gives a node without a rule no regulation to follow, and its export writes
the level 0 term for it; the `.ginml` holds no evidence of any other behaviour.

## 4. The one documented difference: model 146's `Swe1` (T4)

`Swe1` carries both encodings (expression rules and parameter entries). GINsim's export of model
146 follows the parameter table alone for it: the export equals the parameter function over all
64 states of the variables the rule mentions, and differs from the expression function in 12
states — at (`MBF_SBF` = 1, `Sic1` = 1, `Hsl1` = 0, `Cdc6` = 0, any `Clb2`), for instance, the
expression rule for level 2 (`MBF_SBF & !(Hsl1 | (Clb2 & !(Sic1 | Cdc6)))`) holds while the
export selects level 0. No reading of the expression gives the export there. The graph and the
export disagree about this variable, and the corpus records that its exports can hide logical
errors (issue 57): the export was evidently written when the variable carried the parameter table
alone, or the graph was edited afterwards. Neither side is "fixed" — the disagreement is a fact
about the files.

The converters follow the semantics document of the format crate: `to_logical` reads the merged
function (the level-wise maximum of the two encodings — the rule the other 133 both-encoding
variables of the corpus follow, and the rule GINsim's exports follow for every one of them but
this), and reports the variable (`both-encoding-merged`). The comparison tests pin the
consequence, in both comparisons:

- (a) the multivalued export differs from the converted function at `Swe1`, and the test asserts
  that the export equals the parameter function over every state and that the difference is real
  (`the_exports_agree_with_the_ginsim_function_tables`);
- (b) the booleanised export differs from the encoding at `Swe1_b1` and `Swe1_b2` under the
  unary constraint, and the test pins exactly those two bits (`the_boolean_encoding_matches_the_
  booleanized_exports`).

The examination is recorded in `crates/io-ginsim/docs/ginsim-semantics.md`, section 7; this
document does not re-open it.

## 5. The booleanised export and the encoding (comparison b)

GINsim's booleanisation — `source.booleanized.sbml` — was established from the files before the
comparison was written:

- **The naming.** A variable of maximum `m` becomes `x_b1` to `x_bm` (the export's species
  `Hb_b1`, `Hb_b2`, `Hb_b3` for model 172's three-level `Hb`); a Boolean variable keeps its own
  (spelled) id. The mapping is derived from the graph (section 2's spelling rules plus the
  `_b<k>` suffix) and asserted to be exactly the export's species set in all 50 models.
- **The reading of a level.** The export's formulas compare the bits directly: `x >= 1` is
  `x_b1 == 1`, `x == 1` is `x_b1 == 1 & x_b2 == 0` (model 172's `Kni`), and the bits of a
  variable stand in the unary (prefix) pattern — `x_bk` is on exactly when the level is at
  least `k`. The comparison therefore reads the two models under the decoding the common encoding
  documents, and asserts equality **under the unary constraint**: for every multi-valued
  variable, bit `k` implies bit `k-1`. As BDDs over one shared set of state bits, the
  next-state functions of the two models are equal on every state that satisfies the constraint
  — for every bit of every variable the graph gives a rule.
- **The dynamics.** The common encoding moves one level at a time: from the unary pattern of
  level `L` its parallel step gives the unary pattern of `L-1`, `L` or `L+1` (the walk property
  the encoding test proves exhaustively). The booleanised export agrees with it under the
  constraint — the formula shapes confirm it by hand (model 158's `CI_b1` is
  `(CI <= 1 & condition) | (CI == 2)`, model 167's `Bin_b1` is `Bin_b2 | (Bap >= 2)` — the
  one-level-at-a-time shape `t_k | x_b(k+1)` in both) — so the booleanised model carries the
  same one-level-at-a-time dynamics on the valid states.

**Where the two are free to differ, and do.** Off the unary states the two models are not
compared, and they differ: a variable the graph gives no rule is drained by GINsim's booleaniser
toward level 0 one bit at a time (model 172's `Hb_b1` is `Hb_b1 & Hb_b2`), while the common
encoding leaves a variable without a function unchanged. The variables the graph gives no rule
are excluded from the comparison and counted (243 of them across the 50 models), with the shape
assertion of section 3 behind the exclusion. The comparison is an equality under the constraint,
never an equality of the two Boolean networks on every bit assignment, and no model is claimed
to be equal beyond what the constraint proves.

**The one model that needed an examination: 167's `Bin`.** The first run of the comparison
disagreed at `Bin_b1` (and only there, and only in model 167 — model 146's `Swe1` being the
known exception of section 4). The examination:

- The graph: `Bin` (max level 2) carries one expression rule, level 1 when `Bap` — a bare
  reference. Its only incoming edge `Bap:Bin` carries no `minvalue` and effects at levels 2 and
  3 (`effects="2:positive 3:positive"`). The settled reading of a bare reference (the format
  crate's semantics document, section 3.2) gave `Bap >= 1` — the format default of a missing
  `minvalue`.
- The exports: model 167 holds no `source.multivalued.sbml`, but it holds
  `source.biomodels.sbml`, a multivalued SBML in GINsim's export shape, whose `tr_Bin` is
  `fn 1: (Bap >= 2)` — the lowest **effect** level, not the default — and `source.booleanized.
  sbml`, whose `Bin_b1` formula agrees with `Bap >= 2` (its condition is
  `Bin_b2 | (Bap >= 2)` on the unary states). Two exports of the same model read the reference
  the same way; the settled reading was the outlier.
- The resolution: the bare reference reads the edge at the level it acts from, and an edge whose
  effects start above level 1 and that carries no `minvalue` acts from its lowest effect level.
  Every other effects edge of the corpus starts at level 1, where the two readings coincide —
  model 167 is the one model that tells them apart. The format crate's `regulation_threshold`
  was fixed accordingly (its semantics document, section 3.2, records the rule and this
  evidence), and the comparison passes for model 167 from then on.

No other model of comparison (b) needed an examination: of the 50 models, 47 agree with the
encoding as soon as the dangling-condition fix (below) is in, and the two that do not — 146
(section 4) and 167 (this section) — are the two examined here.

**A defect the comparison found in the encoding.** The first runs failed in 45 of the 50 models
with "the condition refers to `X`, which the model does not have": `boolean_encoding` kept a
Boolean variable's condition as it was, so a Boolean variable that named a multi-valued variable
(45 of the 50 booleanised models — model 073's `Spi1`, model 158's `CI`, and so on) left the
encoded model with a condition naming a variable the encoding had removed, which read as level
0. The encoding now reads every condition through the bit plans; the fix is recorded in the
repository's findings and covered by a regression test (`boolean_encoding.rs`,
`a_boolean_variable_naming_a_multi_valued_one_is_read_through_the_bits`).

## 6. Reproducing

```text
BIODIVINE_CORPUS=/sandbox/reference/corpus GINSIM_REQUIRE=1 \
  cargo test -p biodivine-lib-io-logical --features ginsim,sbml --release \
  --test ginsim_corpus -- --nocapture
```

The run reports, among other things:

```text
all 86 models convert, round trip and keep their functions; 201 non-model archive entries
reported; 28 models with a single initial state
all 49 exports agree with the GINsim function tables under the spelling rules (19 ids renamed,
the one documented difference of 146 `Swe1` pinned)
all 50 booleanised exports equal the Boolean encoding under the unary constraint (1734 bits
compared, 243 rule-less or input variables excluded, the documented difference of 146 `Swe1`
pinned)
```

The non-model archive entries of the first line are the entries section 3.9 of the plan asks
conversions to report: `GINsim-data/mutant` (65 models), `GINsim-data/reg2dyn_parameters` (71),
`GINsim-data/modelSimplifier` (49), `GINsim-data/avatar_parameters` (10) and
`GINsim-data/biblio` (6) — 201 entries in all, each reported as a `non-model-archive-entry`
naming the entry.
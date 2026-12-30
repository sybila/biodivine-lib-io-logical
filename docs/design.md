# Design decisions

This document records the structural decisions of these libraries and the reasons for them, so
that a reader can tell a deliberate choice from an oversight. It is written for someone who has
never seen the surrounding project; the decisions stand on their own merits.

## 1. One crate per format, one repository for all of them

The workspace holds one crate per file format, plus a small shared crate and a crate that ties the
formats together:

```text
biodivine-lib-io-logical/
  crates/
    io-core/           biodivine-lib-io-core           diagnostics, spans, expression parsing
    io-aeon/           biodivine-lib-io-aeon
    io-bnet/           biodivine-lib-io-bnet
    io-booleannet/     biodivine-lib-io-booleannet
    io-tabular-qual/   biodivine-lib-io-tabular-qual   feature `xlsx`
    io-ginsim/         biodivine-lib-io-ginsim         uses biodivine-lib-xml-dom
    io-maboss/         biodivine-lib-io-maboss
    io-logical/        biodivine-lib-io-logical        LogicalModel and all conversions
  biodivine-lib-io-logical-py-sys/
```

The SBML and BMA formats keep their own existing repositories
(`biodivine-lib-sbml`, `biodivine-lib-io-bma`) and are joined here as dependencies, not absorbed.

A crate boundary keeps the formats independent: each format has its own version and can move to
its own repository later without dragging the others along. One repository avoids repeating CI,
wrappers and documentation for each crate. The Python binding crate (`biodivine-lib-io-logical-py-sys`)
lives at the top level so that it can depend on the whole workspace as one unit.

## 2. Dependencies point one way

```text
io-core <- format crates <- io-logical -> biodivine-lib-sbml, biodivine-lib-io-bma,
                                        -> biodivine-lib-xml-dom, biodivine-lib-bdd
```

- A format crate depends on `io-core` and on nothing else from this project — except that
  `io-ginsim` uses the XML DOM library (`biodivine-lib-xml-dom`), because the GINsim archive is
  XML. It never mentions `LogicalModel` or another format.
- `io-logical` uses the XML DOM library too: the RDF annotations of an
  SBML document (the BioModels vocabulary, links, the vCard people) are built and read there, because
  `biodivine-lib-sbml` exposes the annotations of an element only as raw XML.
- `io-logical` always contains the conversions of all formats. A Cargo feature per format would only
  save a few seconds of build time, while every combination of the features would have to be tested.
- The crate that owns the older `.aeon`, `.bnet` and BooleanNet parsers
  (`biodivine-lib-param-bn`) delegates to the format crates, so the dependency runs
  `io-aeon`/`io-bnet`/`io-booleannet` <- `biodivine-lib-param-bn`. `io-logical` must not depend on
  `biodivine-lib-param-bn` directly, and `biodivine-lib-param-bn` must not depend on `io-logical`:
  that would be a cycle.
- `io-core` stays small. Something belongs there only if at least two format crates use it.

One-way dependencies keep the build order simple, let each crate be tested alone, and make the
delegation in `biodivine-lib-param-bn` possible without a cycle.

## 3. Every format has its own model, and parsing never converts

A format model holds what its file says: order, comments, annotations, ranks, initial values,
rates, layout, original names. Only whitespace, redundant parentheses and the spelling of
equivalent operators may be lost. For every model `m`, `parse(m.to_string()) == m`: reading a file,
writing it back and reading again must give the same model. Conversion between formats is a separate
step that happens only when the user asks for it, never as a side effect of parsing.

This keeps information from being destroyed before the user knows it exists, and makes the
round-trip property above checkable for every format independently.

## 4. All conversions go through one intermediate model

Conversions go through `LogicalModel`, a format-neutral intermediate model, so that `n` formats
need `n` converters (each to and from the intermediate model) rather than `n²`. Adding a format
means writing two converters, and every existing pair of formats starts working at once.

## 5. Conversions never lose information silently

A conversion returns a `Conversion<T>`: the converted value together with a report. Each report
entry has a stable kebab-case code, the affected variable if there is a single one, and a message.
Content that a format cannot express at all, such as comments, has one entry with the number of
items, so that the report stays readable. If the
*dynamics* of the model would change, the conversion is an error unless an option explicitly asks
for it. Everything else that is dropped or rewritten — a comment, a layout position, a renamed
variable — is a report entry, never a silent loss.

The properties and the name of a model have the same form in all text formats whose comments start
with `#`: the annotations of `.aeon` files, such as `#!name:Toggle` or `#!variable:a:color:red`. For
other tools, they are only comments. The path of a property starts with the object that it belongs
to, and the conversion removes this part, so it is still correct after a variable is renamed. The
keys `variable`, `regulation` and `function` are reserved for this. An annotation of an object that is
not in the model is reported and not included. As a property of the model, it would look like it
describes something, and its meaning would change when the object is added later.

## 6. Parsers report problems from the whole file, with positions

A parser recovers at the next line or element and returns all diagnostics together, each with a
line and a column. Within one expression, it reports only the first syntax problem, because the
later ones are often only its consequences. Unknown content is never skipped silently. Syntax that lies outside a format's
own grammar but that older parsers in this ecosystem accepted (for example `=>` in `.bnet` files)
is accepted with a warning, so that existing files keep working while the user learns what the
format really allows.

## 7. The expression parser is shared, its rules are not

`io-core` has one expression parser that takes a `Dialect`: operators, precedence, associativity,
identifiers, literals and calls. Each format defines its own dialect, because the same operator
spelling can mean different things in different formats. Sharing the parser means that the
diagnostics and the limits are implemented once; keeping the dialects separate means that each
format keeps its own semantics.

**"And" and "or" take any number of operands in every format.** `a & b & c` is one node with three
operands, in the expressions of `io-core` and in every other expression type of this repository.
Generated models have chains of these two operators with more than 100,000 operands, and some files
write them as nested groups: `a & (b & (c & ...))`. Both forms give the same flat node. The cost is
that the original grouping is lost, which section 3 allows because it has no effect on the value.
All other operators have one operand or two: their grouping can matter, and they do not form long
chains in practice.

**The depth of an expression is limited to 500.** With flat chains, the deepest formula in a
collection of over 200 published models has depth 7. Deeper input gives a diagnostic. All code that
works with expressions can therefore be recursive and can use derived trait implementations. The
limit follows from the stack: at depth 500, the most demanding operation of `io-core` needs about
1 MiB in a debug build and 0.3 MiB in a release build, while a thread has 2 MiB by default. The
alternative, a high limit with an explicit stack in every function, needs much more code in each
format crate and conversion.

## 8. Semantics of the intermediate model

- A variable has an identifier, an optional display name, levels `0..=max_level`, an optional
  initial level, and annotations (qualifier and resource pairs, and notes). The maximum level is
  limited to 100, because functions such as the identity have one term per level, and their Boolean
  encoding grows with the cube of the level. Published models use much lower levels.
- Its update function is missing, or it is an ordered list of `(level, condition)` terms and a default
  level. The first term that holds wins.
- When a variable has no update function, it has some function of its regulators, but it is not known
  which one. This is the only meaning of a missing function. The cases that need care are:

  | case | update function | regulators | the level of the variable |
  | --- | --- | --- | --- |
  | unknown function | missing | some | depends on the regulators in an unknown way |
  | unknown constant | missing | none | tends to one level, but it is not known to which one |
  | input | the identity (`x` tends to `x`) | itself, if listed | keeps its initial value |

  In many file formats, a variable without a function and without regulators is an input. The model
  does not use this rule, because a missing function would then have two meanings. For example, `x`
  would keep its level, but after adding the regulation `a -> x`, it would have an unknown function
  of `a`. Instead, inputs are explicit: reading such a format gives them the identity function,
  although it is not in the file.
- There are two kinds of expressions. A *level expression* has a level: it is a variable, a call of an
  uninterpreted function, or a condition (with the level 1 or 0). A *condition* is true or false: it
  is a comparison of a level expression with a constant, or a combination of conditions by "and",
  "or" and "not". There is no arithmetic: only the functions of BMA models use it, and
  they can be converted to conditions.
- An uninterpreted function has a declaration (`FunctionSymbol`) with the highest level of each
  argument and of the result. Of the supported formats, only `.aeon` has such functions, and there
  everything is Boolean. More levels are necessary to describe the unknown function of a
  multi-valued variable. The `.aeon` format has no declarations, but with them, a wrong name or a
  missing argument is an error instead of a second unknown function.
- Variables and functions have separate types of names (`VariableName` and `FunctionName`). Both can
  be any text that is not empty. The names are independent, so a variable and a function can have
  the same one, and with two types it is not possible to use one in place of the other by mistake.
- `turn_unknown_functions_into_symbols` replaces a missing function with a new uninterpreted one. This
  is a separate operation, because a missing function and a named one are different things in the
  files, and most conversions should report the first one as it is.
- A regulation has a source, a target, a sign (positive, negative, dual,
  unrestricted) and an essentiality (essential, inessential, unrestricted). Both are requirements for
  the update function. "Unrestricted" is the default and means that there is no requirement, so they
  have the same meaning for known and unknown functions. Every sign is correct for a source without
  influence, so a regulation can be both dual and inessential.
- There is at most one regulation with the same source and target. Some formats use a positive and a
  negative regulation to describe an effect in both directions, which is a single dual regulation in
  the model.
- Regulations have no thresholds, which are the levels of the source at which the effect starts. The
  update function already contains these levels, and a second copy could disagree with it. SBML does
  not require them for the same reason, and for GINsim, they can be computed from the update
  functions. The cost is that a GINsim file with a different sign for each level is read as a single
  regulation, and that an unknown function can always use all levels of its regulators. If this is
  needed later, a list of thresholds can be added to a regulation without a breaking change.
- The model can have a name. Like the display name of a variable, it is only text for the reader.
- The model, its variables, its regulations and its function symbols have annotations. Those of
  regulations are common in SBML and GINsim files, where they describe the mechanism of an
  interaction.
- Only the model has a history: its creators, contributors and dates. Published models do not have
  creators of single variables, and a date of one can be stored as a property.
- The fields for links, notes and the history follow SBML, which has the most detailed annotations
  of the supported formats. All other annotations are *properties*: a path of keys and a value, as
  in the annotations of `.aeon` files. The model does not interpret them, so tools can store their own
  data without a change of the model. The cost is that a variable name inside of a property does not
  follow when the variable is renamed.
- Variables keep the order of the source file.
- The methods of the model prevent errors that concern one variable. Errors that depend on several
  parts, such as an update function that uses a missing variable, are found by `validate`, so that
  a model can be built in any order.
- Validation also finds terms that are in conflict or never used, and regulations that do not agree
  with the update function. The states in which conditions hold are represented by binary decision
  diagrams (BDDs) of `biodivine-lib-bdd`. The update functions of published models have small BDDs,
  while a search through the states is slow for functions with many terms. A SAT solver would only be
  better for functions that are much larger. BDDs are not visible in the public API, so the library
  can be replaced or updated without breaking changes.
- A regulation of a partially specified variable restricts which uninterpreted functions are
  possible. Validation therefore reports it only when no choice of them agrees with it. To find all
  such cases, it would have to try all functions, whose number grows too fast with the number of
  arguments. The check treats the results of different calls as independent instead: it can miss a
  problem, but it never reports a wrong one.
- When this check finds no problem, validation looks for functions that agree with all regulations of
  the variable. It only tries simple ones, such as constants and the "or" of some arguments, but all
  of them at the same time. If there are none, an issue with the severity *info* says that the result
  is not known. Most partially specified functions do not need it, so the message is still useful when
  a model has many of them.
- The size of a BDD can grow exponentially, so the analysis of each update function has a limit, and
  validation says when it was reached. The limit counts steps instead of time, because the result for
  a model must not depend on the speed of the computer. The default is the same everywhere for the
  same reason. It is low enough for a browser, and applications can choose another one. The analysis
  can also be cancelled.

## 9. Rules per format

Each format has its own conventions where the intermediate model needs one:

- *TabularQual:* terms are ordered by descending level, which is what its documentation intends. On
  export, terms that have another order are made disjoint. A level above the `MaxLevel` raises it,
  because an official example has this mistake.
- *SBML-qual:* terms keep document order, and conflicting terms give a `conflicting-terms`
  warning. On export, overlapping terms are made disjoint by conjoining each condition with the
  negation of the earlier ones. Terms that are already disjoint are written unchanged, and terms that
  are never used are left out. This has a size limit, above which the export fails. A variable that is
  regulated but has no update function is a transition without a list of terms. The format requires
  the list, but AEON writes such documents too, and the alternative is to invent a function.
- *`.bnet`:* constants are `0` and `1`. Probabilistic models parse, but do not convert.
- *Inputs* have identity functions in the intermediate model. They are written in this form to
  `.bnet` and BooleanNet, and in the form that the format has for them to the others. For example, a
  node of MaBoSS without attributes never changes. A variable
  without a rule keeps its level in most formats, so it is read as an input. In `.aeon` files, it has
  an unknown function, as in the intermediate model.
- *Unknown constants* are written as inputs to the formats without unknown functions, and the report
  says so. The long-term behavior for all possible constants is the same.
- *Names* that a target format cannot express are an error by default. A `rename` option rewrites
  them injectively, and the report contains the mapping.
- *GINsim:* a level written after a colon in an expression refers to an **edge**, not to a
  threshold. On export, every level at which a condition changes its value gets an edge,
  and terms are always made disjoint, because GINsim does not define what overlapping levels mean.
  Annotations and a single initial state are converted. The layout and other entries of the archive
  (perturbations, simulation settings) are kept when a GINsim model is edited and saved, and
  reported when one is converted.
- *MaBoSS:* the conversion uses a `.bnd` file and one `.cfg` file, because the parameters in the
  `.cfg` file can change the function of a node. The caller chooses the file when there are several,
  and `from_logical` returns both parts without file names. The rates define the dynamics, not the
  `logic` attribute. The Boolean function of `x` is
  `(!x & rate_up > 0) | (x & !(rate_down > 0))`. It is written in the form of `logic` when both are
  the same function. Otherwise, numbers are replaced by conditions, and arithmetic with several
  nodes is evaluated in all states of these nodes, up to a limit. The loss of the rates is reported,
  and so is a `logic` attribute that disagrees. If a parameter has no value, or a rate is not a
  finite number, the conversion gives an error that names it. On export,
  `rate_up = @logic ? $u_x : 0` and `rate_down = @logic ? 0 : $d_x`, with all parameters set to 1 in
  the `.cfg`. An initial level is the value of `istate`. It is reported as lost when it is random.
- *BMA:* update functions are arithmetic over scaled levels. They are read as the conditions under
  which the rounded result reaches each level, and written as `max`, `min` and `1 - x` over
  conditions that are 0 or 1. Ranges are shifted to start at zero. A variable without a function has
  the default one, `avg(activators) - avg(inhibitors)`, so it is not an input. BMA moves a variable
  by at most one level per step; the intermediate model does not describe steps, so this is only
  documented. An unrestricted sign of a regulation is written as the one that follows from the form of
  the update function, and a grid is written as the layout, because BMA does not show models without
  one.

## 10. Multi-valued to Boolean conversion

Turning a multi-valued model into a Boolean one is a feature of the intermediate model, so it works
for every format at once. Variable `x` with maximum level `m` becomes Boolean variables `x_b1`
through `x_bm`, and the value of a state is the number of active bits before the first one that is
not active. Hence `x >= k` becomes `x_b1 & ... & x_bk`. With `t_k` the condition under which the
function selects a level of at least `k`, bit `k` updates to
`x_b1 & ... & x_b(k-1) & (t_k | (x_bk & x_b(k+1)))`, leaving out the bits that do not exist. This
moves the level one step at a time, which the documentation states.

This is the encoding of Van Ham, which other tools also use. It does not define the update of states
that do not represent a level, such as `x_b1 = 0, x_b2 = 1`. The functions above are the ones of
bioLQM, so converted models have the same dynamics in both tools. All attractors consist of states
that represent a level, for synchronous and asynchronous updates. A simpler function that only uses
the neighboring bits, `(t_k & x_b(k-1)) | x_b(k+1)`, can have additional synchronous cycles.
The price is that a bit depends on all lower bits of the same variable.

Uninterpreted functions are encoded in the same way as variables: one Boolean function for each level
of the result, and one Boolean argument for each level of an argument. The arguments are conditions
such as `x >= 2`, not the variables themselves, so a function only gets arguments that represent a
level. Missing functions are turned into uninterpreted ones first. Without this, nothing would say
that the bits of the variable belong together. This is also done for Boolean variables, so every
variable of the result has an update function.

The regulations are encoded as well. Signs are kept, because the level increases with each bit, and
each `t_k` increases with the level that the function selects. A multi-valued function that depends
on a regulator does not have to do so in each of its bits, so most essential regulations become
unrestricted. An inessential one stays inessential.

The size of the result can grow with the cube of `m`, which is one reason for the limit of 100
levels in section 8. A conversion to a Boolean format does this only when an option asks for it.

## 11. Technical choices

- Edition 2024 and `rust-version = "1.95"` in every crate. The verification script builds with
  1.95, so the floor is checked, not just declared.
- Parsers are hand-written.
- There are few dependencies. A new one needs a reason in the commit message.
- Nothing contacts the network at run time.

## Current state

The repository is filled one crate at a time, starting with `io-core`. The table in the
[README](../README.md) shows which crates exist. The other sections of this document also describe
the crates that will be added later.

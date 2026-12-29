# API guidelines

These guidelines apply to every crate in this workspace and to its future Python bindings. They
exist because no human reviews the API of each crate, so the guidelines take the place of that
review: a change that follows them is acceptable without further discussion, and a deviation needs
a reason in the commit message.

## 1. Every format crate has the same shape

A crate that reads and writes one file format exposes the same small set of items, with the same
names:

```rust
pub struct BnetModel { /* private fields */ }

impl BnetModel {
    pub fn new() -> Self;
    pub fn parse(input: &str) -> Result<Parsed<Self>, ParseError>;
    // read and edit accessors
}

impl Display for BnetModel { /* renders the file format */ }
impl FromStr for BnetModel { /* parses, without the warnings */ }
```

- `Parsed<T>` has a `value` field and a `warnings` list. It is the success type of a parser that
  can succeed with complaints.
- `ParseError` is never empty: it holds all diagnostics of the failed input, not just the first.
- Binary formats replace `parse` with `read_bytes` or `read_path`; formats that span several files
  replace it with `read_parts` and give `Display` a matching `write_*` counterpart. Everything
  else — the accessors, the error type, the round-trip guarantee — stays the same.
- The crate that ties the formats together (`biodivine-lib-io-logical`) adds one public module per
  format, and each of those modules has exactly two functions:

  ```rust
  pub fn to_logical(model: &FormatModel) -> Result<Conversion<LogicalModel>, ConversionError>;
  pub fn from_logical(model: &LogicalModel, options: &ConversionOptions) -> Result<Conversion<FormatModel>, ConversionError>;
  ```

  No other function is public in a format module of that crate.

## 2. Types

- Fields are private. Construction goes through `new`, or through a builder whose methods cannot
  produce an invalid value. Plain data structs without invariants (such as `Annotations`,
  `ModelHistory` and `Person`) may expose public fields.
- Names, levels and positions are distinct types, not bare strings and integers, wherever a
  mix-up is possible. A level is a `u32`.
- No `bool` parameter in a public function: use an enum or an options struct, so that a call site
  reads as what it means.
- Options structs implement `Default`, are `#[non_exhaustive]`, and grow through `with_*` methods.
- Public enums are `#[non_exhaustive]` unless the format's definition closes them (a sign, an
  operator, a fixed set of kinds).
- Public types implement `Debug`, `Clone` and `PartialEq`, plus `Eq` and `Hash` where possible, and
  are `Send + Sync`.
- Third-party types do not appear in public signatures. The exception is the project's own
  library types (for example the XML DOM types used by the SBML and GINsim code).
- Every expression type represents "and" and "or" with a list of operands. All other operators have
  one operand or two.
- The same concept has the same name in every crate. The shared vocabulary is: *variable*,
  *level*, *regulation*, *sign*, *update function*, *term*, *condition*, *annotation*,
  *diagnostic*, *report*. A format model may use the format's own word for a concept, and its
  documentation then gives the translation.

## 3. Functions

- Getters have no `get_` prefix: `model.variables()`, not `model.get_variables()`.
- `find_*` returns an `Option`.
- `set_*`, `add_*` and `remove_*` return a `Result` when they can break an invariant.
- `to_*` borrows, `into_*` consumes.
- Iteration order is deterministic and documented. Public APIs return iterators or slices, not
  fresh collections where a view would do.
- A function that may panic is not public. For values that are written in code, a macro can move the
  check to the compiler: `variable_name!("a")` has no error to handle, and an empty name does not
  compile.
- Input from a file never causes a panic, a stack overflow, or memory use out of proportion to the
  input: function tables and archive sizes have limits that options can raise. The depth of
  expressions has a fixed limit (`Expression::MAX_DEPTH`), so functions that work with expressions
  can be recursive.
- Reading never touches the file system unless the name says so (`read_path`).

## 4. Errors

- Each crate has few error types. They implement `Error`, `Send`, `Sync` and `'static`, and they
  carry data — spans, names, the offending value — not only text.
- A diagnostic code is stable, written in kebab-case, unique within its crate, and listed in the
  crate documentation.
- A message says what is wrong, where, and what was expected.

## 5. Size and documentation

- Make an item public only if a user of the library needs it. When in doubt, keep it private:
  adding an item later is easy, removing one is a breaking change.
- Each item has one canonical path. Crate roots re-export the public API; internal modules stay
  private.
- Every public item has documentation. Every crate and module has an example that compiles and
  starts from a realistic task. Crate documentation lists what the format can express, what the
  crate supports, and what it does not support.

## 6. Python bindings

- The bindings follow the layering of the `biodivine-py` repository: a thin `_sys` crate mirrors
  the Rust items one by one, and the Python package adds the protocols and convenient argument
  types on top.
- `str(model)` gives the file format, `repr` a short summary. Models support `==` and, where it is
  natural, `len`, `in` and iteration.
- A failed parse raises an exception carrying `diagnostics`, each with `code`, `message`, `line`
  and `column`. A conversion returns an object with `value` and `report`.
- Everything has type information, and the global interpreter lock is released around parsing,
  writing and conversion.

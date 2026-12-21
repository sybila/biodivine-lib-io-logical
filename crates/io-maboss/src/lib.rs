//! Reading and writing the MaBoSS format: a Boolean network whose dynamics are stochastic
//! transition rates, held in a `.bnd` file with any number of `.cfg` run-configuration files.
//!
//! MaBoSS is a simulator of Boolean networks with stochastic rates: every node of the network
//! flips according to rates that are arithmetic and Boolean expressions over the parameters of
//! the model, the state of the nodes and the aliases of the node's own attributes. The `.bnd`
//! file holds the network; a `.cfg` file holds the run configuration — the values of the
//! parameters, the initial states, the seed and the other settings of a simulation. One network
//! may come with several configurations.
//!
//! # What the format can express
//!
//! A `.bnd` file holds, in file order:
//!
//! - node declarations `node NAME { … }`, each with its attributes — `logic` (the update
//!   function), `rate_up` and `rate_down` (the rates), `init`, `init_cond` and any other name
//!   the file gives them —, each attribute holding an expression or a string;
//! - compact declarations `NAME : expr` and `NAME , expr`, a node whose logic is written on one
//!   line; the header `targets , factors` of the old `.bnet` shape is recognised and kept as its
//!   own element;
//! - `SINGLE_EXPRESSION expr ;`, one expression held on its own;
//! - comments of the three kinds the file writes: `//`, `/* */` and `#` at the beginning of a
//!   line.
//!
//! An expression holds names of nodes, parameters `$name`, aliases `@name` of the attributes of
//! the node, numbers, calls of the functions a user links into the simulation, the operators
//! `& | ^ == != <= >= < > + - * /` (written also as `&&`, `||`, `AND`, `OR`, `XOR`, `NOT`, in any
//! case) and the conditional `c ? a : b`. The rates define the dynamics of the format, not the
//! `logic` attribute; [`BndModel::derive_functions`] derives the Boolean function of every node
//! from them, with the parameter values of a run configuration.
//!
//! A `.cfg` file holds parameter assignments `$x = e;`, run settings `key = e;` (`max_time`,
//! `sample_count`, `seed_pseudorandom` and the others the reference implementation knows), node
//! attributes `N.attr = e;` (`istate`, `is_internal`, `refstate`, `in_graph`, …), schedules
//! `N.attr = time: e, …;`, initial-state groups `[A, B].istate = 0.5[0], 0.5[1];`, the empty
//! declaration `;` and the two comments the file writes. Its expressions are the ones of the
//! format restricted to the operators its lexer produces: `! + - * / < > ^` and the conditional,
//! with `TRUE` and `FALSE` as the numbers 1 and 0.
//!
//! # What this crate supports
//!
//! - reading a model — [`MaBoSSModel::read_parts`] from the parts the caller holds, the
//!   multi-file form of the format, and [`std::str::FromStr`] for [`MaBoSSModel`] (or
//!   [`BndModel::parse`]) for the single-`.bnd` case; writing it back —
//!   [`MaBoSSModel::write_parts`] and [`std::fmt::Display`] of the two file types;
//! - the semantics of the rates: [`BndModel::derive_functions`] derives the Boolean function of
//!   every node from its rates and the parameter values of a configuration, reports whether the
//!   `logic` attribute agrees with it, and names every parameter without a value and every rate
//!   whose sign is not a number (see [`BndModel::derive_functions`] and [`ParameterValues`]
//!   for the rules and their evidence);
//! - the evaluation of a prepared expression — [`evaluate`] with [`EvalIssue`] — the meaning of
//!   every operator of the format as the reference engine gives it, which a conversion uses to
//!   read the rates state by state;
//! - the whole content of both files: every declaration, every attribute, the comments, the
//!   initial states including the groups, the schedules and the run settings;
//! - round trips: for every model `m`, `parse(m.to_string())` equals `m` — only whitespace,
//!   redundant parentheses and the spelling of equivalent operators are lost;
//! - population models are recognised and rejected: a `.bnd` file with `DIVISION { … }` or
//!   `DEATH { … }` declarations or `#CELL(…)` references, and a `.cfg` file with `pop_istate`
//!   groups, `custom_pop_output` or `#cell(…)` references, are population models — models of a
//!   population of cells — and reading one fails with the `population-model` diagnostic naming
//!   every marker. The reference implementation reads population models with a different parser;
//!   this crate reads and writes Boolean models.
//!
//! # What this crate does not support
//!
//! - the population models above;
//! - the simulation: the derived function is the function of one step of the dynamics; the
//!   stochastic timing of the flips is the business of the simulator;
//! - the conversion to and from other model formats: that is the business of
//!   `biodivine-lib-io-logical`, whose `maboss` feature brings this crate in.
//!
//! # The vocabulary
//!
//! The model uses the words of the format and gives the translation: a **node** is a *variable*,
//! its **attributes** are the update function (`logic`), the rates (`rate_up`, `rate_down`) and
//! whatever else the file assigns to it, a **parameter** is a value the rate expressions read,
//! an **initial state** is the `istate` of a node, and every problem of a reading is a
//! **diagnostic** with a stable kebab-case code, listed below.
//!
//! # Diagnostic codes
//!
//! Errors (the reading fails; the [`biodivine_lib_io_core::ParseError`] holds every one of them,
//! never just the first):
//!
//! - `unexpected-token` — a token stands where the grammar does not allow it: two expressions in
//!   a row, an operator the file cannot write, a `:` without its `?`, a `,` outside a call;
//! - `unexpected-end-of-input` — the file ends in the middle of a declaration or an expression;
//! - `unterminated-string` — a string `"` without its closing quote (a `.bnd` file);
//! - `unterminated-comment` — a block comment `/*` without its closing `*/`;
//! - `population-model` — a marker of a population model: `DIVISION { … }`, `DEATH { … }`,
//!   `#CELL(…)`, `pop_istate`, `custom_pop_output`, `#cell(…)`;
//! - `nesting-too-deep` — an expression nests more grouping constructs than the limit of
//!   [`dialect`];
//! - `missing-bnd-part` — the parts of a reading hold no `.bnd` file;
//! - `multiple-bnd-parts` — the parts hold more than one `.bnd` file;
//! - `unexpected-part` — a part of a reading is named neither `.bnd` nor `.cfg`.
//!
//! A parse never succeeds with warnings; [`biodivine_lib_io_core::Parsed`] is the return type
//! because every format crate has it, and the warnings list of a successful reading is empty.
//!
//! The derivation of the rates fails with a [`DerivationError`], whose variants name the
//! offender — `MissingParameter`, `UnknownAlias`, `AliasCycle`, `UnknownFunction`,
//! `UnknownNode`, `RateNotDecidable`, `AliasExpansionTooLarge`, `DuplicateNode` and
//! `UnresolvableParameter`; [`BndModel::derive_functions`] gives the rule of each.
//!
//! # Example
//!
//! ```
//! use std::str::FromStr;

//! use biodivine_lib_io_core::parse_expression;
//! use biodivine_lib_io_maboss::{Attribute, MaBoSSModel};
//!
//! // Read a network, then change one node's rate in place.
//! let mut model = MaBoSSModel::from_str(
//!     "node a { rate_up = 1; rate_down = 0; }\nnode b { rate_up = 0; rate_down = 1; }\n",
//! )
//! .expect("a valid network");
//! let b = model.network_mut().node_mut("b").expect("the network declares b");
//! b.set_attribute(Attribute::expression(
//!     "rate_up",
//!     parse_expression(&biodivine_lib_io_maboss::dialect(), "a")
//!         .expect("a valid expression")
//!         .into_value(),
//! ));
//! assert!(model.network().to_string().contains("rate_up = a"));
//! // Reading the written file back gives the same model.
//! let again = MaBoSSModel::from_str(&model.network().to_string()).expect("valid");
//! assert_eq!(again.network(), model.network());
//! ```

mod bnd;
mod comment;
mod derive;
mod dialect;
mod error;
mod eval;
mod expr;
mod lexer;
mod model;
mod runconfig;

pub use crate::bnd::{
    Attribute, AttributeValue, BndModel, Element, NodeDecl, NodeItem, ShorthandNode,
    ShorthandSeparator, SingleExpression, Terminator,
};
pub use crate::comment::{Comment, CommentKind};
pub use crate::derive::{
    Derivation, DerivationError, DerivationOptions, DerivedNode, DynamicsSource, LogicComparison,
    ParameterValues,
};
pub use crate::dialect::dialect;
pub use crate::error::ModelError;
pub use crate::eval::{EvalIssue, evaluate};
pub use crate::model::{ConfigPart, MaBoSSModel};
pub use crate::runconfig::{
    IStateGroup, IStateTerm, NodeAttribute, NodeSchedule, ParameterAssignment, RunConfigElement,
    RunConfigModel, RunSetting, ScheduleEntry,
};

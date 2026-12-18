// Every test binary of this directory compiles this module, and each one uses only the part it
// needs: the generator for the randomized test, the evaluators for the comparisons, the model
// shapes for the generator. The unused part is dead code in the binaries that do not use it.
#![allow(dead_code)]

//! The shared helpers of the derivation tests: a fixed-seed generator and an independent
//! evaluation of the MaBoSS expression semantics.
//!
//! The evaluation here is deliberately a second implementation of the semantics, written from
//! the reference grammars and the reference engine's expression classes, not a call into the
//! crate under test: the randomized test compares the derived function against it, and a bug
//! in the crate cannot hide behind a shared code path.

/// A fixed-seed xorshift generator: the same pattern as the property tests of the workspace,
/// so every run is deterministic and a failure is always reproducible.
pub struct Rng(u64);

impl Rng {
    /// The generator seeded with `seed` (any seed but zero).
    pub fn new(seed: u64) -> Self {
        Rng(seed | 1)
    }

    /// The next 64-bit value.
    pub fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }

    /// A value below `limit` (never zero).
    pub fn below(&mut self, limit: usize) -> usize {
        assert!(limit > 0);
        let limit = u64::try_from(limit).expect("a usize fits in a u64");
        usize::try_from(self.next() % limit).expect("the remainder fits in a usize")
    }

    /// A value in the range `low..=high`, one decimal place: the generator picks one of a
    /// thousand steps of the range.
    pub fn number(&mut self, low: f64, high: f64) -> f64 {
        let step = u32::try_from(self.next() % 1000).expect("below 1000 fits in a u32");
        let value = low + f64::from(step) * (high - low) / 1000.0;
        (value * 10.0).round() / 10.0
    }
}

/// One node of a generated model: its name and its attributes, in the order the file writes
/// them.
#[derive(Debug, Clone)]
pub struct GeneratedNode {
    /// The name of the node.
    pub name: String,
    /// The attributes of the node, in file order: a name and the expression it is assigned.
    pub attributes: Vec<(String, Tree)>,
    /// Whether the node is written as a compact declaration `NAME : expr` (its `logic` is the
    /// expression, and it has no other attributes).
    pub shorthand: bool,
}

impl GeneratedNode {
    /// The expression of the attribute `name`, when the file gives one.
    pub fn attribute(&self, name: &str) -> Option<&Tree> {
        self.attributes
            .iter()
            .find(|(attribute, _)| attribute == name)
            .map(|(_, tree)| tree)
    }

    /// The `.bnd` text of the declaration.
    pub fn to_bnd(&self) -> String {
        if self.shorthand {
            let logic = self.attribute("logic").expect("a shorthand has its logic");
            return format!("{} : {};\n", self.name, logic.to_bnd());
        }
        let mut out = format!("node {} {{\n", self.name);
        for (name, tree) in &self.attributes {
            out.push_str(&format!("    {name} = {};\n", tree.to_bnd()));
        }
        out.push_str("}\n");
        out
    }
}

/// An expression of a generated model: the tree the test renders to `.bnd` text and evaluates
/// itself, so the text and the evaluation cannot drift apart.
#[derive(Debug, Clone)]
pub enum Tree {
    /// A name of a node: its value in the state.
    Node(String),
    /// A parameter `$name`: its value from the configuration.
    Param(String),
    /// An alias `@name`: the expression of the attribute of the same node.
    Alias(String),
    /// A number.
    Num(f64),
    /// `!a`
    Not(Box<Tree>),
    /// `a & b`
    And(Box<Tree>, Box<Tree>),
    /// `a | b`
    Or(Box<Tree>, Box<Tree>),
    /// `a ^ b`
    Xor(Box<Tree>, Box<Tree>),
    /// `a + b`, `a - b`, `a * b`
    Add(Box<Tree>, Box<Tree>),
    Sub(Box<Tree>, Box<Tree>),
    Mul(Box<Tree>, Box<Tree>),
    /// `a / b`
    Div(Box<Tree>, Box<Tree>),
    /// `a < b`, `a > b`, `a <= b`, `a >= b`, `a == b`, `a != b`
    Lt(Box<Tree>, Box<Tree>),
    Gt(Box<Tree>, Box<Tree>),
    Le(Box<Tree>, Box<Tree>),
    Ge(Box<Tree>, Box<Tree>),
    Eq(Box<Tree>, Box<Tree>),
    Ne(Box<Tree>, Box<Tree>),
    /// `c ? a : b`
    Cond(Box<Tree>, Box<Tree>, Box<Tree>),
}

impl Tree {
    /// The `.bnd` text of the expression, with the operators the format writes canonically.
    pub fn to_bnd(&self) -> String {
        match self {
            Tree::Node(name) => name.clone(),
            Tree::Param(name) => format!("${name}"),
            Tree::Alias(name) => format!("@{name}"),
            Tree::Num(value) => format_number(*value),
            Tree::Not(inner) => format!("!({})", inner.to_bnd()),
            Tree::And(left, right)
            | Tree::Or(left, right)
            | Tree::Xor(left, right)
            | Tree::Add(left, right)
            | Tree::Sub(left, right)
            | Tree::Mul(left, right)
            | Tree::Div(left, right)
            | Tree::Lt(left, right)
            | Tree::Gt(left, right)
            | Tree::Le(left, right)
            | Tree::Ge(left, right)
            | Tree::Eq(left, right)
            | Tree::Ne(left, right) => {
                let symbol = match self {
                    Tree::And(..) => "&",
                    Tree::Or(..) => "|",
                    Tree::Xor(..) => "^",
                    Tree::Add(..) => "+",
                    Tree::Sub(..) => "-",
                    Tree::Mul(..) => "*",
                    Tree::Div(..) => "/",
                    Tree::Lt(..) => "<",
                    Tree::Gt(..) => ">",
                    Tree::Le(..) => "<=",
                    Tree::Ge(..) => ">=",
                    Tree::Eq(..) => "==",
                    Tree::Ne(..) => "!=",
                    _ => unreachable!(),
                };
                format!("({} {} {})", left.to_bnd(), symbol, right.to_bnd())
            }
            Tree::Cond(condition, on_true, on_false) => {
                format!(
                    "({} ? {} : {})",
                    condition.to_bnd(),
                    on_true.to_bnd(),
                    on_false.to_bnd()
                )
            }
        }
    }

    /// The value of the expression in a state, with the parameter values and the attributes of
    /// the node it stands in. `resolve` gives the value of an alias; [`None`] is a problem the
    /// caller decides.
    ///
    /// This is the semantics of the reference engine, written again: the Boolean operators cast
    /// with the C `(bool)` — anything but the number 0 holds — the arithmetic is the machine's,
    /// and the conditional evaluates only the branch it selects.
    pub fn eval<'t>(
        &self,
        state: &std::collections::HashMap<String, bool>,
        params: &std::collections::HashMap<String, f64>,
        resolve: &dyn Fn(&str) -> Option<&'t Tree>,
    ) -> f64 {
        match self {
            Tree::Node(name) => flag(
                *state
                    .get(name)
                    .unwrap_or_else(|| panic!("the state holds {name}")),
            ),
            Tree::Param(name) => *params
                .get(name)
                .unwrap_or_else(|| panic!("the values hold {name}")),
            Tree::Alias(name) => {
                let target = resolve(name).unwrap_or_else(|| panic!("the node defines @{name}"));
                target.eval(state, params, resolve)
            }
            Tree::Num(value) => *value,
            Tree::Not(inner) => flag(inner.eval(state, params, resolve) == 0.0),
            Tree::And(left, right) => flag(
                left.eval(state, params, resolve) != 0.0
                    && right.eval(state, params, resolve) != 0.0,
            ),
            Tree::Or(left, right) => flag(
                left.eval(state, params, resolve) != 0.0
                    || right.eval(state, params, resolve) != 0.0,
            ),
            Tree::Xor(left, right) => flag(
                (left.eval(state, params, resolve) != 0.0)
                    ^ (right.eval(state, params, resolve) != 0.0),
            ),
            Tree::Add(left, right) => {
                left.eval(state, params, resolve) + right.eval(state, params, resolve)
            }
            Tree::Sub(left, right) => {
                left.eval(state, params, resolve) - right.eval(state, params, resolve)
            }
            Tree::Mul(left, right) => {
                left.eval(state, params, resolve) * right.eval(state, params, resolve)
            }
            Tree::Div(left, right) => {
                left.eval(state, params, resolve) / right.eval(state, params, resolve)
            }
            Tree::Lt(left, right) => {
                flag(left.eval(state, params, resolve) < right.eval(state, params, resolve))
            }
            Tree::Gt(left, right) => {
                flag(left.eval(state, params, resolve) > right.eval(state, params, resolve))
            }
            Tree::Le(left, right) => {
                flag(left.eval(state, params, resolve) <= right.eval(state, params, resolve))
            }
            Tree::Ge(left, right) => {
                flag(left.eval(state, params, resolve) >= right.eval(state, params, resolve))
            }
            Tree::Eq(left, right) => {
                flag(left.eval(state, params, resolve) == right.eval(state, params, resolve))
            }
            Tree::Ne(left, right) => {
                flag(left.eval(state, params, resolve) != right.eval(state, params, resolve))
            }
            Tree::Cond(condition, on_true, on_false) => {
                if condition.eval(state, params, resolve) != 0.0 {
                    on_true.eval(state, params, resolve)
                } else {
                    on_false.eval(state, params, resolve)
                }
            }
        }
    }
}

/// The number a Boolean holds: 1 or 0, the way the C cast `(bool)` gives it back.
pub fn flag(value: bool) -> f64 {
    f64::from(u8::from(value))
}

/// A number as the `.bnd` file writes it.
pub fn format_number(value: f64) -> String {
    if value.fract() == 0.0 && value.abs() < 1e15 {
        format!("{value:.1}")
    } else {
        format!("{value}")
    }
}

/// The value of an expression tree of `biodivine-lib-io-core` — a derived function, or one of
/// the file's own rates — with every leaf resolved by `resolve`: a name of a node, the value of
/// a parameter, an alias `@name`. The operators are the ones of the reference engine, written
/// again here: the Boolean operators cast with the C `(bool)`, the arithmetic is the machine's,
/// the conditional evaluates only the branch it selects.
///
/// This is the independent evaluation path of the tests: it shares no code with the crate.
pub fn eval_core(
    expr: &biodivine_lib_io_core::Expression,
    resolve: &dyn Fn(&str) -> Option<f64>,
) -> f64 {
    use biodivine_lib_io_core::Expression;
    match expr {
        Expression::Literal { text, .. } => parse_literal(text)
            .unwrap_or_else(|| panic!("the derived expression holds a readable number: {text}")),
        Expression::Identifier { name, .. } => {
            resolve(name).unwrap_or_else(|| panic!("the resolver holds the leaf {name}"))
        }
        Expression::Call {
            name, arguments, ..
        } => {
            // The two functions the reference implementation builds in
            // (`engine/src/BuiltinFunctions.cc`).
            let mut args = Vec::with_capacity(arguments.len());
            for argument in arguments {
                args.push(eval_core(argument, resolve));
            }
            match (name.as_str(), args.as_slice()) {
                ("log", [value]) => value.ln(),
                ("log", [value, base]) => value.ln() / base.ln(),
                ("exp", [value]) => value.exp(),
                ("exp", [value, base]) => (value * base.ln()).exp(),
                _ => panic!("a derived expression holds no such call: {name}"),
            }
        }
        Expression::Prefix { operator, operand } => {
            let value = eval_core(operand, resolve);
            match operator.as_str() {
                "!" => flag(value == 0.0),
                "-" => -value,
                "+" => value,
                other => panic!("the operator table holds {other}"),
            }
        }
        Expression::Infix {
            left,
            operator,
            right,
        } => {
            let left = eval_core(left, resolve);
            let right = eval_core(right, resolve);
            match operator.as_str() {
                "+" => left + right,
                "-" => left - right,
                "*" => left * right,
                "/" => left / right,
                "==" => flag(left == right),
                "!=" => flag(left != right),
                "<" => flag(left < right),
                "<=" => flag(left <= right),
                ">" => flag(left > right),
                ">=" => flag(left >= right),
                "&" => flag(left != 0.0 && right != 0.0),
                "|" => flag(left != 0.0 || right != 0.0),
                "^" => flag((left != 0.0) ^ (right != 0.0)),
                other => panic!("the operator table holds {other}"),
            }
        }
        Expression::Conditional {
            condition,
            on_true,
            on_false,
        } => {
            if eval_core(condition, resolve) != 0.0 {
                eval_core(on_true, resolve)
            } else {
                eval_core(on_false, resolve)
            }
        }
    }
}

/// The number a literal of the format denotes.
fn parse_literal(text: &str) -> Option<f64> {
    if text.eq_ignore_ascii_case("true") {
        return Some(1.0);
    }
    if text.eq_ignore_ascii_case("false") {
        return Some(0.0);
    }
    text.parse().ok()
}

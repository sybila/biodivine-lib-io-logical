use crate::ModelError;
use crate::dialect::is_constant;
use crate::function::visit_names;
use crate::model::Element;
use biodivine_lib_io_core::Span;
use std::collections::{HashMap, HashSet};

/// How the lines of a model use names. With it, the time to check a new line does not depend on the
/// size of the model.
#[derive(Debug, Clone, Default)]
pub(crate) struct Symbols {
    names: HashMap<String, Symbol>,
    /// The number of regulations for each source and target.
    regulations: HashMap<(String, String), usize>,
}

/// The number of times that a name is used in each role.
#[derive(Debug, Clone, Default)]
struct Symbol {
    /// As a variable: the source or target of a regulation, or the target of an update function.
    declarations: usize,
    /// As the target of an update function.
    functions: usize,
    /// In an update function, without arguments. This is a variable if the name is declared, and a
    /// function with no arguments otherwise.
    mentions: usize,
    /// In an update function, with arguments in parentheses.
    calls: usize,
    /// The number of arguments of the calls.
    arity: usize,
}

/// One use of a name.
#[derive(Debug, Clone, Copy)]
enum Use {
    Declaration,
    Mention,
    Call(usize),
}

/// A reason why a line cannot be added to a model.
pub(crate) struct Problem {
    pub(crate) error: ModelError,
    /// The part of the update function that causes the problem, if it is not the whole line.
    pub(crate) span: Option<Span>,
}

impl Symbols {
    /// The problems that `element` would cause, at most one for each name.
    pub(crate) fn check(&self, element: &Element) -> Vec<Problem> {
        if let Some(error) = self.find_duplicate(element) {
            return vec![Problem { error, span: None }];
        }
        let mut problems = Vec::new();
        let mut rejected = HashSet::new();
        // The names must also be used consistently within the new line.
        let mut own = Symbols::default();
        visit_uses(element, &mut |name, usage, span| {
            let conflict = self.find_conflict(name, usage);
            match conflict.or_else(|| own.find_conflict(name, usage)) {
                Some(error) if rejected.insert(name) => problems.push(Problem { error, span }),
                Some(_) => {}
                None => own.count(name, usage, |count| *count += 1),
            }
        });
        problems
    }

    pub(crate) fn add(&mut self, element: &Element) {
        self.update(element, |count| *count += 1);
    }

    /// Reverts [`Symbols::add`].
    pub(crate) fn remove(&mut self, element: &Element) {
        self.update(element, |count| *count -= 1);
    }

    fn update(&mut self, element: &Element, change: fn(&mut usize)) {
        match element {
            Element::Regulation(regulation) => {
                let source = regulation.source().to_string();
                let pair = (source, regulation.target().to_string());
                change(self.regulations.entry(pair).or_default());
            }
            Element::Function(function) => {
                let target = function.target().to_string();
                change(&mut self.names.entry(target).or_default().functions);
            }
            Element::Comment(_) | Element::Annotation(_) => {}
        }
        visit_uses(element, &mut |name, usage, _| {
            self.count(name, usage, change)
        });
    }

    fn count(&mut self, name: &str, usage: Use, change: fn(&mut usize)) {
        let symbol = self.names.entry(name.to_owned()).or_default();
        match usage {
            Use::Declaration => change(&mut symbol.declarations),
            Use::Mention => change(&mut symbol.mentions),
            Use::Call(arity) => {
                change(&mut symbol.calls);
                symbol.arity = arity;
            }
        }
    }

    fn find_duplicate(&self, element: &Element) -> Option<ModelError> {
        match element {
            Element::Regulation(regulation) => {
                let source_name = regulation.source().to_string();
                let pair = (source_name, regulation.target().to_string());
                let is_duplicate = self.regulations.get(&pair).is_some_and(|&count| count > 0);
                let (source_name, target) = pair;
                is_duplicate.then_some(ModelError::DuplicateRegulation {
                    source_name,
                    target,
                })
            }
            Element::Function(function) => {
                let symbol = self.names.get(function.target().as_str())?;
                (symbol.functions > 0).then(|| ModelError::DuplicateFunction {
                    target: function.target().to_string(),
                })
            }
            Element::Comment(_) | Element::Annotation(_) => None,
        }
    }

    fn find_conflict(&self, name: &str, usage: Use) -> Option<ModelError> {
        let symbol = self.names.get(name)?;
        let is_variable = symbol.declarations > 0;
        let is_called = symbol.calls > 0;
        let name = name.to_owned();
        let found = match usage {
            Use::Declaration if is_called => {
                return Some(ModelError::VariableFunctionClash { name });
            }
            Use::Call(_) if is_variable => {
                return Some(ModelError::VariableFunctionClash { name });
            }
            Use::Declaration => return None,
            Use::Mention if is_variable => return None,
            Use::Mention => 0,
            Use::Call(arity) => arity,
        };
        let expected = match (is_called, symbol.mentions > 0) {
            (true, _) => symbol.arity,
            (false, true) => 0,
            (false, false) => return None,
        };
        (found != expected).then_some(ModelError::InconsistentArity {
            name,
            expected,
            found,
        })
    }
}

/// Visits every use of a name of a variable or a function, starting with the declarations.
fn visit_uses<'a>(element: &'a Element, visit: &mut impl FnMut(&'a str, Use, Option<Span>)) {
    match element {
        Element::Regulation(regulation) => {
            visit(regulation.source().as_str(), Use::Declaration, None);
            visit(regulation.target().as_str(), Use::Declaration, None);
        }
        Element::Function(function) => {
            visit(function.target().as_str(), Use::Declaration, None);
            visit_names(function.function(), &mut |name, arguments, span| {
                if !is_constant(name) {
                    visit(name, arguments.map_or(Use::Mention, Use::Call), Some(span));
                }
            });
        }
        Element::Comment(_) | Element::Annotation(_) => {}
    }
}

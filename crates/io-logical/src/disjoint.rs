use crate::conversion::levels::merge_neighbors;
use crate::search::{Satisfiability, Search};
use crate::{Condition, LogicalModel, Term, UpdateFunction, VariableName};
use cancel_this::Cancellable;

impl LogicalModel {
    /// Changes the conditions of all update functions so that at most one term of a function holds
    /// in each state. The behavior of the model stays the same.
    ///
    /// The first term that holds decides the result of an update function, so a condition can
    /// overlap with the conditions before it. Some formats, such as SBML-qual, do not have this
    /// rule and need conditions that do not overlap. This method adds the negation of the earlier
    /// conditions where it is necessary. Terms that already do not overlap are not changed.
    ///
    /// # Errors
    ///
    /// The search for overlaps can take long for large functions. The result is an error only when
    /// a trigger of the [`cancel_this`] crate stops it.
    pub fn make_terms_disjoint(&mut self) -> Cancellable<()> {
        let result = self.make_terms_disjoint_within(usize::MAX)?;
        result.expect("the limit is not reached");
        Ok(())
    }

    /// The same as [`LogicalModel::make_terms_disjoint`], but adds at most `limit` parts of
    /// conditions. When this is not enough for a function, its neighboring terms with the same level
    /// are merged. When this does not help, it returns the variable where it stopped, and the model
    /// stays the same.
    pub(crate) fn make_terms_disjoint_within(
        &mut self,
        mut limit: usize,
    ) -> Cancellable<Result<(), VariableName>> {
        let search = Search::new(self);
        let mut functions = Vec::new();
        for variable in self.variables() {
            let Some(function) = variable.update_function() else {
                functions.push(None);
                continue;
            };
            let before = limit;
            let mut disjoint = disjoint_function(&search, function, &mut limit)?;
            if disjoint.is_none() {
                limit = before;
                let terms = merge_neighbors(function.terms());
                let merged = UpdateFunction::new(terms, function.default_level());
                disjoint = disjoint_function(&search, &merged, &mut limit)?;
            }
            if disjoint.is_none() {
                return Ok(Err(variable.name().clone()));
            }
            functions.push(disjoint);
        }
        for (variable, function) in self.variables.iter_mut().zip(functions) {
            variable
                .set_update_function(function)
                .expect("the levels of the function are the same");
        }
        Ok(Ok(()))
    }
}

/// Returns `None` when more than `limit` parts of conditions have to be added.
pub(crate) fn disjoint_function(
    search: &Search<'_>,
    function: &UpdateFunction,
    limit: &mut usize,
) -> Cancellable<Option<UpdateFunction>> {
    let mut terms: Vec<Term> = Vec::new();
    for (index, term) in function.terms().iter().enumerate() {
        let mut parts = vec![term.condition().clone()];
        for earlier in &function.terms()[..index] {
            let both = [(term.condition(), true), (earlier.condition(), true)];
            // When the search cannot decide, the negation is necessary to be sure.
            if search.satisfy(&both)? != Satisfiability::Unsatisfiable {
                match limit.checked_sub(earlier.condition().size()) {
                    Some(remaining) => *limit = remaining,
                    None => return Ok(None),
                }
                parts.push(!earlier.condition().clone());
            }
        }
        terms.push(Term::new(term.level(), Condition::and(parts)));
    }
    Ok(Some(UpdateFunction::new(terms, function.default_level())))
}

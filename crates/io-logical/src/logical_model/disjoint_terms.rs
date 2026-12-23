use crate::logical_model::search::{Satisfiability, Search};
use crate::{Condition, LogicalModel, Term, UpdateFunction};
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
        let search = Search::new(self);
        let make_disjoint = |function: &UpdateFunction| disjoint_function(&search, function);
        let functions = self.variables.iter().map(|it| it.update_function());
        let functions: Vec<Option<UpdateFunction>> = functions
            .map(|it| it.map(make_disjoint).transpose())
            .collect::<Cancellable<_>>()?;
        for (variable, function) in self.variables.iter_mut().zip(functions) {
            variable
                .set_update_function(function)
                .expect("the levels of the function are the same");
        }
        Ok(())
    }
}

fn disjoint_function(
    search: &Search<'_>,
    function: &UpdateFunction,
) -> Cancellable<UpdateFunction> {
    let mut terms: Vec<Term> = Vec::new();
    for (index, term) in function.terms().iter().enumerate() {
        let mut parts = vec![term.condition().clone()];
        for earlier in &function.terms()[..index] {
            let both = [(term.condition(), true), (earlier.condition(), true)];
            // When the search cannot decide, the negation is necessary to be sure.
            if search.satisfy(&both)? != Satisfiability::Unsatisfiable {
                parts.push(!earlier.condition().clone());
            }
        }
        terms.push(Term::new(term.level(), Condition::and(parts)));
    }
    Ok(UpdateFunction::new(terms, function.default_level()))
}

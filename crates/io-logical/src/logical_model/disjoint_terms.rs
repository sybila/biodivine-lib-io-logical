use crate::logical_model::declarations::Declarations;
use crate::logical_model::state_set::{Interrupted, StateSet, StateSetManager};
use crate::{Condition, LogicalModel, Term, UpdateFunction};
use cancel_this::Cancellable;

impl LogicalModel {
    /// Changes the conditions of all update functions so that at most one term of a function holds
    /// in each state. The behavior of the model stays the same.
    ///
    /// The first term that holds decides the result of an update function, so a condition can
    /// overlap with the conditions before it. Some formats, such as SBML-qual, do not have this
    /// rule and need conditions that do not overlap. This method adds the negation of the earlier
    /// conditions where it is necessary. Terms that already do not overlap are not changed, and terms
    /// that are never used are removed.
    ///
    /// The analysis of an update function stops after [`LogicalModel::DEFAULT_ANALYSIS_LIMIT`] steps.
    /// The remaining terms of the function are then changed even if it is not necessary. Use
    /// [`LogicalModel::make_terms_disjoint_with_limit`] for another limit.
    ///
    /// # Errors
    ///
    /// The result is an error only when a trigger of the [`cancel_this`] crate stops the analysis. The
    /// model is not changed in this case.
    pub fn make_terms_disjoint(&mut self) -> Cancellable<()> {
        self.make_terms_disjoint_with_limit(Self::DEFAULT_ANALYSIS_LIMIT)
    }

    /// The same as [`LogicalModel::make_terms_disjoint`], but the analysis of each update function can
    /// take at most `max_steps`. See [`LogicalModel::DEFAULT_ANALYSIS_LIMIT`] for the meaning of a
    /// step.
    ///
    /// # Errors
    ///
    /// The result is an error only when a trigger of the [`cancel_this`] crate stops the analysis. The
    /// model is not changed in this case.
    pub fn make_terms_disjoint_with_limit(&mut self, max_steps: usize) -> Cancellable<()> {
        let declarations = Declarations::new(self);
        let make_disjoint = |function: &UpdateFunction| {
            let result = make_disjoint(function, &declarations, max_steps, &mut { usize::MAX })?;
            Ok(result.expect("the size has no limit"))
        };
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

/// See [`LogicalModel::make_terms_disjoint_with_limit`]. Subtracts the size of the added conditions from
/// `max_size`. The result is `None` when they are larger than that.
pub(crate) fn make_disjoint(
    function: &UpdateFunction,
    declarations: &Declarations<'_>,
    max_steps: usize,
    max_size: &mut usize,
) -> Cancellable<Option<UpdateFunction>> {
    let overlaps = find_overlaps(function, declarations, max_steps)?;
    let sizes: Vec<_> = function
        .terms()
        .iter()
        .map(|it| it.condition().size())
        .collect();
    let added = overlaps
        .iter()
        .flatten()
        .flatten()
        .map(|index| sizes[*index]);
    let Some(remaining) = max_size.checked_sub(added.sum()) else {
        return Ok(None);
    };
    *max_size = remaining;
    Ok(Some(add_negations(function, &overlaps)))
}

/// For each term, the earlier terms that can hold in the same state, or `None` when the term is never
/// used. When the analysis is too large, these are all earlier terms.
fn find_overlaps(
    function: &UpdateFunction,
    declarations: &Declarations<'_>,
    max_steps: usize,
) -> Cancellable<Vec<Option<Vec<usize>>>> {
    let mut overlaps = Vec::new();
    match compare_terms(function, declarations, max_steps, &mut overlaps) {
        Err(Interrupted::Cancelled(cancelled)) => return Err(cancelled),
        Err(Interrupted::TooLarge) => {
            let remaining = overlaps.len()..function.terms().len();
            overlaps.extend(remaining.map(|index| Some((0..index).collect())));
        }
        Ok(()) => {}
    }
    Ok(overlaps)
}

fn compare_terms(
    function: &UpdateFunction,
    declarations: &Declarations<'_>,
    max_steps: usize,
    overlaps: &mut Vec<Option<Vec<usize>>>,
) -> Result<(), Interrupted> {
    let mut manager = StateSetManager::new(declarations, max_steps);
    // The positions of the terms that are used, and the states in which they hold.
    let mut states: Vec<(usize, StateSet)> = Vec::new();
    let mut covered = StateSet::empty();
    for (index, term) in function.terms().iter().enumerate() {
        let holds = manager.satisfying(term.condition())?;
        if manager.is_subset(&holds, &covered)? {
            overlaps.push(None);
            continue;
        }
        let mut overlapping = Vec::new();
        // Most terms do not overlap, so it is not necessary to compare all pairs.
        if !manager.are_disjoint(&holds, &covered)? {
            for (index, earlier) in &states {
                if !manager.are_disjoint(&holds, earlier)? {
                    overlapping.push(*index);
                }
            }
        }
        covered = manager.union(&covered, &holds)?;
        states.push((index, holds));
        overlaps.push(Some(overlapping));
    }
    Ok(())
}

fn add_negations(function: &UpdateFunction, overlaps: &[Option<Vec<usize>>]) -> UpdateFunction {
    let terms = function.terms();
    let disjoint = terms
        .iter()
        .zip(overlaps)
        .filter_map(|(term, overlapping)| {
            let negations = overlapping
                .as_ref()?
                .iter()
                .map(|index| !terms[*index].condition().clone());
            let parts = [term.condition().clone()].into_iter().chain(negations);
            Some(Term::new(term.level(), Condition::and(parts)))
        });
    UpdateFunction::new(disjoint.collect(), function.default_level())
}

//! Making the terms of an update function disjoint, so that at most one term can hold in any
//! state.
//!
//! [`LogicalModel::disjoint_update_functions`] rewrites every specified update function of a
//! model into one whose term conditions are pairwise disjoint, **preserving the selected level in
//! every state**. It is the machinery a target format uses when its rules must not overlap (the
//! SBML-qual specification requires that states where several terms hold give them equal levels;
//! disjoint conditions satisfy that requirement outright), and it is reusable for any analysis
//! that needs one term per state.
//!
//! # How it works
//!
//! Each condition after the first is conjoined with the negation of every earlier condition that
//! can hold together with it:
//!
//! ```text
//! c'_i = c_i AND (NOT c_0) AND ... AND (NOT c_(i-1))
//! ```
//!
//! A negation is left out when the model *proves* that the two conditions never hold together
//! (the proof enumerates the states over which the conditions range; see
//! [`AnalysisOptions::state_space_limit`](crate::AnalysisOptions::state_space_limit)), because
//! such a pair is already disjoint and the negation would only grow the condition. A pair whose
//! joint state cannot be decided — one condition contains a call of an uninterpreted function, a
//! name the model does not define, or the state space is beyond the limit — keeps its negation:
//! conjoining is syntactically sound whatever the call means, and nothing is guessed at.
//!
//! The rewrite preserves the semantics exactly. The first term that holds in a state is the same
//! before and after — the negations only remove states where an earlier term already won — so
//! the selected level of every state is unchanged, term order is unchanged, and a term that was
//! reachable stays reachable. Conditions that are already disjoint are written unchanged, and
//! the default level is carried over as it is.
//!
//! ```
//! use biodivine_lib_io_logical::{
//!     ComparisonOperator, Condition, Level, LogicalModel, Term, UpdateFunction, Variable,
//!     VariableName,
//! };
//!
//! // The classic overlapping definition of a level from a decreasing condition chain: all
//! // three conditions hold at `ci = 0`.
//! let ci = VariableName::new("ci").unwrap();
//! let cro = VariableName::new("cro").unwrap();
//! let mut model = LogicalModel::new();
//! let mut ci_variable = Variable::new(ci.clone());
//! ci_variable.set_max_level(Level::new(3)).unwrap();
//! model.add_variable(ci_variable).unwrap();
//! let mut cro_variable = Variable::new(cro.clone());
//! cro_variable.set_max_level(Level::new(3)).unwrap();
//! model.add_variable(cro_variable).unwrap();
//! model
//!     .set_update_function(
//!         &cro,
//!         UpdateFunction::Specified {
//!             terms: vec![
//!                 Term::new(
//!                     Level::new(3),
//!                     Condition::comparison(ci.clone(), ComparisonOperator::Less, Level::new(1)),
//!                 ),
//!                 Term::new(
//!                     Level::new(2),
//!                     Condition::comparison(ci.clone(), ComparisonOperator::Less, Level::new(2)),
//!                 ),
//!                 Term::new(
//!                     Level::new(1),
//!                     Condition::comparison(ci, ComparisonOperator::Less, Level::new(3)),
//!                 ),
//!             ],
//!             default_level: Level::new(0),
//!         },
//!     )
//!     .unwrap();
//!
//! let disjoint = model.disjoint_update_functions();
//! // The conditions are now pairwise disjoint, and in every state the same level is selected:
//! // `ci` = 0, 1, 2, 3 give `cro` = 3, 2, 1, 0.
//! let terms = disjoint
//!     .find_variable(&cro)
//!     .unwrap()
//!     .update_function()
//!     .terms()
//!     .unwrap();
//! assert_eq!(terms.len(), 3);
//! ```

use crate::analysis::{QueryVerdict, satisfiability};
use crate::condition::Condition;
use crate::logical_model::LogicalModel;
use crate::update::{Term, UpdateFunction};
use crate::validation::AnalysisOptions;

impl LogicalModel {
    /// A copy of the model in which every specified update function has pairwise disjoint term
    /// conditions, selecting the same level in every state as the original. The crate
    /// documentation has a section on term disjointness: how the rewrite works, what it
    /// preserves, and what a target format uses it for.
    ///
    /// Conditions that are already disjoint stay as they are; a pair whose overlap the model
    /// proves impossible keeps both conditions unchanged; a pair whose overlap cannot be decided
    /// (a call of an uninterpreted function, an unknown name, or a state space beyond
    /// [`AnalysisOptions::state_space_limit`]) is made disjoint by conjoining the negation. The
    /// order of the terms, their levels, the default level and every unknown update function are
    /// carried over unchanged.
    pub fn disjoint_update_functions(&self) -> LogicalModel {
        self.disjoint_update_functions_with_options(&AnalysisOptions::new())
    }

    /// A copy of the model in which every specified update function has pairwise disjoint term
    /// conditions, deciding overlaps within the state-space limit of `options`. See
    /// [`disjoint_update_functions`](Self::disjoint_update_functions).
    pub fn disjoint_update_functions_with_options(
        &self,
        options: &AnalysisOptions,
    ) -> LogicalModel {
        let mut result = self.clone();
        for variable in result.variables_mut() {
            let disjoint = disjoint_update_function(
                self,
                variable.update_function(),
                options.state_space_limit(),
            );
            *variable.update_function_mut() = disjoint;
        }
        result
    }
}

/// The disjoint version of one update function, deciding overlaps within `state_space_limit`
/// states. Crate-internal: the format converters of this crate use it per variable while they
/// build their output, and the public surface is the model-level pair above.
pub(crate) fn disjoint_update_function(
    model: &LogicalModel,
    function: &UpdateFunction,
    state_space_limit: u64,
) -> UpdateFunction {
    let UpdateFunction::Specified {
        terms,
        default_level,
    } = function
    else {
        return UpdateFunction::Unknown;
    };
    let mut disjoint = Vec::with_capacity(terms.len());
    for (index, term) in terms.iter().enumerate() {
        if index == 0 {
            // The first term has nothing to be disjoint from.
            disjoint.push(term.clone());
            continue;
        }
        let mut factors = vec![term.condition().clone()];
        for earlier in &terms[..index] {
            let verdict = satisfiability(
                model,
                &[term.condition(), earlier.condition()],
                state_space_limit,
            );
            // Keep the negation unless the model proves the pair disjoint: an undecidable pair
            // (a call, an unknown name, a state space beyond the limit) keeps it, because
            // conjoining the negation is sound whatever the call means.
            if !matches!(verdict, QueryVerdict::Unsatisfiable) {
                factors.push(!earlier.condition().clone());
            }
        }
        disjoint.push(Term::new(term.level(), Condition::and(factors)));
    }
    UpdateFunction::Specified {
        terms: disjoint,
        default_level: *default_level,
    }
}

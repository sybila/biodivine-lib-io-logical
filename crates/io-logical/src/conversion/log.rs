use crate::{
    Annotations, Conversion, ConversionError, Essentiality, LogicalModel, Regulation, ReportEntry,
    VariableName,
};
use std::collections::HashSet;

/// Collects what happens during a conversion.
#[derive(Default)]
pub(crate) struct Log {
    report: Vec<ReportEntry>,
    errors: Vec<ReportEntry>,
}

impl Log {
    /// Adds an entry to the report.
    pub(crate) fn report(
        &mut self,
        code: &'static str,
        variable: Option<&VariableName>,
        message: impl Into<String>,
    ) {
        self.report.push(ReportEntry::new(code, variable, message));
    }

    /// Adds a reason why the model cannot be converted. The conversion can continue to find more.
    pub(crate) fn error(
        &mut self,
        code: &'static str,
        variable: Option<&VariableName>,
        message: impl Into<String>,
    ) {
        self.errors.push(ReportEntry::new(code, variable, message));
    }

    /// Reports items that the result cannot contain, if there are any. The name of the items is in
    /// singular.
    pub(crate) fn dropped(&mut self, code: &'static str, count: usize, item: &str) {
        match count {
            0 => {}
            1 => self.report(code, None, format!("1 {item} is not included")),
            _ => self.report(code, None, format!("{count} {item}s are not included")),
        }
    }

    /// Reports the display names and annotations of a model, for formats that cannot express them.
    pub(crate) fn dropped_descriptions(&mut self, model: &LogicalModel) {
        let variables = model.variables();
        let display_names = variables.iter().filter(|it| it.display_name().is_some());
        self.dropped(
            "display-names-dropped",
            display_names.count(),
            "display name",
        );
        let of_variables = variables.iter().map(|it| it.annotations());
        let annotations = of_variables.chain([model.annotations()]).map(count_items);
        self.dropped("annotations-dropped", annotations.sum(), "annotation");
    }

    /// Reports the initial levels of a model, for formats that cannot express them.
    pub(crate) fn dropped_initial_levels(&mut self, model: &LogicalModel) {
        let variables = model.variables().iter();
        let count = variables.filter(|it| it.initial_level().is_some()).count();
        self.dropped("initial-levels-dropped", count, "initial level");
    }

    /// Reports what a model says about the essentiality of regulations, for formats that cannot
    /// express it.
    pub(crate) fn dropped_essentiality(&mut self, model: &LogicalModel) {
        let is_restricted = |it: &&Regulation| it.essentiality() != Essentiality::Unrestricted;
        let count = model.regulations().iter().filter(is_restricted).count();
        self.dropped("essentiality-dropped", count, "essentiality statement");
    }

    /// Adds the error for a conversion that was stopped by the [`cancel_this`] crate.
    pub(crate) fn cancelled(&mut self) {
        self.error("cancelled", None, "the conversion was cancelled");
    }

    /// Fails if a part of the model uses something that is not in the model. Reports the
    /// uninterpreted functions that are not used.
    pub(crate) fn check_structure(&mut self, model: &LogicalModel) -> Result<(), ConversionError> {
        for issue in model.validate_structure() {
            self.error(issue.code(), Some(issue.variable()), issue.to_string());
        }
        self.check()?;
        self.dropped_functions(model);
        Ok(())
    }

    /// Reports the uninterpreted functions that are declared, but not used. No format can express
    /// them, because `.aeon` files have no declarations.
    fn dropped_functions(&mut self, model: &LogicalModel) {
        let calls: HashSet<&str> = model
            .find_calls()
            .into_iter()
            .map(|(name, _)| name)
            .collect();
        let functions = model.functions().iter();
        let count = functions.filter(|it| !calls.contains(it.name())).count();
        self.dropped("functions-dropped", count, "unused uninterpreted function");
    }

    /// Fails if there was an error.
    pub(crate) fn check(&mut self) -> Result<(), ConversionError> {
        ConversionError::new(std::mem::take(&mut self.errors)).map_or(Ok(()), Err)
    }

    /// The result of the whole conversion.
    pub(crate) fn finish<T>(mut self, value: T) -> Result<Conversion<T>, ConversionError> {
        self.check()?;
        Ok(Conversion::new(value, self.report))
    }
}

/// The number of links, notes, people and dates.
pub(crate) fn count_items(annotations: &Annotations) -> usize {
    annotations.links.len() + annotations.notes.len() + count_people_and_dates(annotations)
}

/// The number of the annotations that are only useful for a whole model.
pub(crate) fn count_people_and_dates(annotations: &Annotations) -> usize {
    let dates = [&annotations.created, &annotations.modified];
    annotations.creators.len()
        + annotations.contributors.len()
        + dates.into_iter().flatten().count()
}

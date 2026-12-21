//! The machinery the sheets share: reading their CSV text into typed entries, with every problem
//! reported together and positioned in the source of the model.

use biodivine_lib_io_core::{Diagnostic, Severity, Span, TextInput};

use crate::csvutil::{cell_spans, read_csv, value_offset_map};
use crate::rule::{self, RuleProblem};

/// One part of the input: the text of one sheet, and where it sits in the source a diagnostic
/// points at.
pub(crate) struct SourcePart<'a> {
    /// The name of the file the sheet came from, for the messages.
    pub file_name: &'a str,
    /// The text of the sheet (a byte-order mark already removed).
    pub text: &'a str,
    /// The text the positions of the diagnostics refer to: the whole text form of the model for
    /// a parse of that form, the file itself for a part read on its own.
    pub source: &'a TextInput,
    /// The byte offset of the sheet text within `source`.
    pub base: usize,
}

/// Builds the diagnostics of one sheet.
pub(crate) struct SheetCtx<'a, 'b> {
    pub(crate) part: &'a SourcePart<'b>,
    pub errors: Vec<Diagnostic>,
    pub warnings: Vec<Diagnostic>,
}

impl<'a, 'b> SheetCtx<'a, 'b> {
    pub fn new(part: &'a SourcePart<'b>) -> Self {
        Self {
            part,
            errors: Vec::new(),
            warnings: Vec::new(),
        }
    }

    /// A diagnostic at a span relative to the sheet text.
    pub fn error(&mut self, code: &str, span: Span, message: impl Into<String>) {
        self.push(code, Severity::Error, span, message);
    }

    /// A warning at a span relative to the sheet text; the content stays in the model.
    pub fn warn(&mut self, code: &str, span: Span, message: impl Into<String>) {
        self.push(code, Severity::Warning, span, message);
    }

    fn push(&mut self, code: &str, severity: Severity, span: Span, message: impl Into<String>) {
        let span = Span::new(self.part.base + span.start(), self.part.base + span.end());
        let position = self.part.source.position(span.start());
        let message = message.into();
        self.dispatch(
            severity,
            Diagnostic::new(
                code,
                severity,
                span,
                position,
                format!("{message} [in {}]", self.part.file_name),
            ),
        );
    }

    fn dispatch(&mut self, severity: Severity, diagnostic: Diagnostic) {
        if severity.is_error() {
            self.errors.push(diagnostic);
        } else {
            self.warnings.push(diagnostic);
        }
    }

    /// A diagnostic about a rule, whose problems carry spans relative to the text of the rule
    /// cell. The map from the cell value to the source turns them into exact positions.
    pub fn rule_problem(&mut self, cell: (usize, usize), rule_text: &str, problem: &RuleProblem) {
        let text = self.part.text;
        let map = value_offset_map(text, cell, rule_text);
        let within = |offset: usize| {
            map.get(offset)
                .copied()
                .filter(|&mapped| mapped >= cell.0 && mapped <= cell.1)
                .unwrap_or(cell.0)
        };
        let start = within(problem.span.start());
        let end = within(problem.span.end()).max(start);
        self.error(
            problem.code,
            Span::new(start, end.max(start + 1)),
            problem.message.clone(),
        );
    }
}

/// Reads the CSV text of one sheet and returns its records and per-cell spans.
///
/// A CSV that the `csv` crate refuses is an error of the sheet (`invalid-csv`); the spans come
/// from the small scanner of [`crate::csvutil`], and when the two disagree about the number of
/// records — only on inputs that are not well-formed CSV — the caller falls back to whole-record
/// spans.
pub(crate) struct SheetText {
    pub records: Vec<Vec<String>>,
    pub spans: Vec<Vec<(usize, usize)>>,
    /// Set when the scanner and the `csv` crate disagree about the record structure.
    pub spans_unreliable: bool,
}

pub(crate) fn read_sheet(ctx: &mut SheetCtx<'_, '_>) -> Option<SheetText> {
    let text = ctx.part.text;
    match read_csv(text) {
        Ok(records) => {
            let spans = cell_spans(text);
            let spans_unreliable = spans.len() != records.len();
            Some(SheetText {
                records,
                spans,
                spans_unreliable,
            })
        }
        Err(message) => {
            ctx.error("invalid-csv", Span::new(0, text.len()), message);
            None
        }
    }
}

/// The span of the cell `index` of the record `record`, when the scanner and the `csv` crate
/// agree about the structure of the text. The caller falls back to a wider span (the whole sheet)
/// when this returns `None`, which happens only on inputs that are not well-formed CSV.
pub(crate) fn cell_span(sheet: &SheetText, record: usize, index: usize) -> Option<(usize, usize)> {
    if sheet.spans_unreliable {
        return None;
    }
    sheet.spans.get(record)?.get(index).copied()
}

/// The suffix of a repeated column: `Relation` is `Relation1`, `Notes12` is `Notes12`.
///
/// The specification writes the repeated columns as `Relation[1, 2, …]` and the reference
/// implementation accepts the bare prefix and a numeric suffix (`spec.py::is_repeated_column`).
pub(crate) fn repeated(name: &str, prefix: &str) -> Option<u32> {
    if name == prefix {
        return Some(1);
    }
    let suffix = name.strip_prefix(prefix)?;
    if suffix.is_empty() || !suffix.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    suffix.parse().ok()
}

/// Extends the repeated columns of a sheet so that every value of one kind has a cell.
///
/// The writer of a sheet writes a cell only up to its last column of each kind, and a hand-built
/// entry may hold more relations, identifiers or notes than the sheet has columns: without this,
/// the surplus would be dropped silently when the model is written. The new columns are appended
/// after the last one, numbered after the highest suffix the kind already holds, so the header
/// stays the numbered form the format defines.
///
/// `needed` holds, for the three kinds in the order relations, identifiers, notes, how many
/// values the entry holds; `build` turns a kind (0, 1 or 2) and a suffix into the column;
/// `suffix_of` answers the suffix of a column of one kind, if it is of that kind.
pub(crate) fn ensure_repeated_columns<C>(
    columns: &mut Vec<C>,
    needed: [usize; 3],
    build: impl Fn(usize, u32) -> C,
    suffix_of: impl Fn(&C) -> Option<(usize, u32)>,
) {
    for (kind, &needed_count) in needed.iter().enumerate() {
        let mut highest = 0;
        let mut count = 0;
        for column in columns.iter() {
            if let Some((column_kind, suffix)) = suffix_of(column)
                && column_kind == kind
            {
                highest = highest.max(suffix);
                count += 1;
            }
        }
        while count < needed_count {
            highest += 1;
            columns.push(build(kind, highest));
            count += 1;
        }
    }
}

/// Whether `text` is an SBML SId (specification §3): ASCII, a letter or `_` first, then letters,
/// digits and `_`.
pub(crate) fn is_sid(text: &str) -> bool {
    let mut chars = text.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    if !(first.is_ascii_alphabetic() || first == '_') {
        return false;
    }
    chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// Parses a rule cell and checks it against the species list.
///
/// Returns the tree, or every problem; the problems carry spans relative to `rule_text`.
pub(crate) fn parse_checked_rule(
    rule_text: &str,
    resolve: &dyn Fn(&str) -> bool,
) -> Result<biodivine_lib_io_core::Expression, Vec<RuleProblem>> {
    let expression = rule::parse_rule(rule_text)?;
    let problems = rule::check_rule(&expression, resolve);
    if problems.is_empty() {
        Ok(expression)
    } else {
        Err(problems)
    }
}

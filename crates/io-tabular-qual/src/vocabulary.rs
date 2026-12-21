//! The controlled vocabulary of the format: the values the specification fixes for the `Type`,
//! `Constant` and `Sign` columns, and the qualifiers the `Relation` columns may hold.
//!
//! Specification §2.2.5: the Appendix sheet holds "controlled vocabularies and allowed option
//! lists referenced by Type, Constant, Relation, Sign". The lists below are the ones of the
//! specification (Tables 2 and 3, §3 "Qualifiers"), which the reference implementation encodes
//! the same way (`tabularqual/spec.py`). A cell whose value is outside a list is kept as written
//! and reported with the warning `unknown-vocabulary-value`; the model never drops it.

use std::fmt;
use std::str::FromStr;

/// The role a species plays in the network: the `Type` column of the Species sheet.
///
/// ```
/// use biodivine_lib_io_tabular_qual::SpeciesType;
///
/// assert_eq!("Input".parse::<SpeciesType>().unwrap(), SpeciesType::Input);
/// // The reference implementation matches the vocabulary case-insensitively.
/// assert_eq!("input".parse::<SpeciesType>().unwrap(), SpeciesType::Input);
/// assert!("external".parse::<SpeciesType>().is_err());
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SpeciesType {
    /// The species is driven from outside the model.
    Input,
    /// The species is neither an input nor an output.
    Internal,
    /// The species is read by the environment.
    Output,
}

impl SpeciesType {
    /// The vocabulary of the `Type` column, in the order of the specification.
    pub const ALL: [SpeciesType; 3] = [
        SpeciesType::Input,
        SpeciesType::Internal,
        SpeciesType::Output,
    ];

    /// The canonical spelling of the type, as the specification writes it.
    pub fn label(self) -> &'static str {
        match self {
            SpeciesType::Input => "Input",
            SpeciesType::Internal => "Internal",
            SpeciesType::Output => "Output",
        }
    }
}

impl fmt::Display for SpeciesType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.label())
    }
}

impl FromStr for SpeciesType {
    type Err = UnknownVocabularyValue;

    /// Parses a `Type` value, case-insensitively as the reference implementation does.
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.to_ascii_lowercase().as_str() {
            "input" => Ok(SpeciesType::Input),
            "internal" => Ok(SpeciesType::Internal),
            "output" => Ok(SpeciesType::Output),
            _ => Err(UnknownVocabularyValue(s.to_owned())),
        }
    }
}

/// The contribution of a regulator: the `Sign` column of the Interactions sheet.
///
/// ```
/// use biodivine_lib_io_tabular_qual::Sign;
///
/// assert_eq!("negative".parse::<Sign>().unwrap(), Sign::Negative);
/// assert_eq!("Dual".parse::<Sign>().unwrap(), Sign::Dual);
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Sign {
    /// The regulator raises the level.
    Positive,
    /// The regulator lowers the level.
    Negative,
    /// The regulator does both, depending on the state.
    Dual,
    /// The sign is not known.
    Unknown,
}

impl Sign {
    /// The vocabulary of the `Sign` column, in the order of the specification.
    pub const ALL: [Sign; 4] = [Sign::Positive, Sign::Negative, Sign::Dual, Sign::Unknown];

    /// The canonical spelling of the sign, as the specification writes it.
    pub fn label(self) -> &'static str {
        match self {
            Sign::Positive => "positive",
            Sign::Negative => "negative",
            Sign::Dual => "dual",
            Sign::Unknown => "unknown",
        }
    }
}

impl fmt::Display for Sign {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.label())
    }
}

impl FromStr for Sign {
    type Err = UnknownVocabularyValue;

    /// Parses a `Sign` value, case-insensitively as the reference implementation does.
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.to_ascii_lowercase().as_str() {
            "positive" => Ok(Sign::Positive),
            "negative" => Ok(Sign::Negative),
            "dual" => Ok(Sign::Dual),
            "unknown" => Ok(Sign::Unknown),
            _ => Err(UnknownVocabularyValue(s.to_owned())),
        }
    }
}

/// Whether `value` is one of the two values of the `Constant` column.
pub(crate) fn is_constant_value(value: &str) -> bool {
    matches!(value.to_ascii_lowercase().as_str(), "true" | "false")
}

/// The qualifiers of the biology annotation (`bqbiol`), specification §3.
pub(crate) const BQBIOL_RELATIONS: &[&str] = &[
    "is",
    "hasVersion",
    "isVersionOf",
    "isDescribedBy",
    "hasPart",
    "isPartOf",
    "hasProperty",
    "isPropertyOf",
    "encodes",
    "isEncodedBy",
    "isHomologTo",
    "occursIn",
    "hasTaxon",
];

/// The qualifiers of the model annotation (`bqmodel`), specification §3.
pub(crate) const BQMODEL_RELATIONS: &[&str] = &[
    "is",
    "isDerivedFrom",
    "isDescribedBy",
    "isInstanceOf",
    "hasInstance",
];

/// Whether `value` is a qualifier of either kind, case-insensitively as the reference
/// implementation matches them.
pub(crate) fn is_relation(value: &str) -> bool {
    let lower = value.to_ascii_lowercase();
    BQBIOL_RELATIONS
        .iter()
        .chain(BQMODEL_RELATIONS)
        .any(|known| known.to_ascii_lowercase() == lower)
}

/// A value that is outside a controlled vocabulary.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnknownVocabularyValue(String);

impl UnknownVocabularyValue {
    /// The value as written.
    pub fn value(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for UnknownVocabularyValue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "`{}` is not in the controlled vocabulary", self.0)
    }
}

impl std::error::Error for UnknownVocabularyValue {}

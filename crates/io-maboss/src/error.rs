//! The errors of editing a model in place.

/// Why an edit of a [`BndModel`](crate::BndModel) or a
/// [`RunConfigModel`](crate::RunConfigModel) failed.
#[derive(Debug, Clone, PartialEq, thiserror::Error)]
#[non_exhaustive]
pub enum ModelError {
    /// An index passed to a `remove_*` method is not a position of the collection.
    #[error("there is no element at index {index}; the collection holds {len}")]
    IndexOutOfRange {
        /// The index that was passed.
        index: usize,
        /// How many elements the collection holds.
        len: usize,
    },
}

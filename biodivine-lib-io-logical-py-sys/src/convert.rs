//! Small conversions between Python arguments, Rust values and Python classes.

use crate::errors::{model_error, parse_error};
use biodivine_lib_io_core::{Dialect, Expression, parse_expression};
use pyo3::prelude::*;
use std::fmt::Display;
use std::str::FromStr;

/// Copies Rust values into their Python classes.
pub(crate) fn wrap_all<'a, T: Clone + 'a, P: From<T>>(
    items: impl IntoIterator<Item = &'a T>,
) -> Vec<P> {
    items.into_iter().cloned().map(P::from).collect()
}

/// Takes Rust values out of their Python classes.
pub(crate) fn unwrap_all<P, T: From<P>>(objects: Vec<P>) -> Vec<T> {
    objects.into_iter().map(T::from).collect()
}

/// The texts of all items.
pub(crate) fn texts(items: impl IntoIterator<Item = impl ToString>) -> Vec<String> {
    items.into_iter().map(|item| item.to_string()).collect()
}

/// Copies pairs of texts.
pub(crate) fn text_pairs<'a>(
    items: impl IntoIterator<Item = (&'a str, &'a str)>,
) -> Vec<(String, String)> {
    let copy = |(first, second): (&str, &str)| (first.to_owned(), second.to_owned());
    items.into_iter().map(copy).collect()
}

/// Creates the name of a variable. Each format has its own type with its own rules.
pub(crate) fn name<T: FromStr<Err: Display>>(text: &str) -> PyResult<T> {
    text.parse().map_err(model_error)
}

/// Parses an expression, which is always a text in Python.
pub(crate) fn expression(dialect: &Dialect, text: &str) -> PyResult<Expression> {
    let parsed = parse_expression(dialect, text).map_err(parse_error)?;
    Ok(parsed.into_value())
}

/// The `__repr__` of an object that is described by a short text.
pub(crate) fn repr(class: &str, text: impl Display) -> String {
    format!("{class}({:?})", text.to_string())
}

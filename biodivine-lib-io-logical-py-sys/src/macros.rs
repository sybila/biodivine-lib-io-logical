//! The macros that define the Python classes.

/// Defines a Python class that holds one value of a Rust type.
///
/// ```text
/// class! {
///     /// The documentation in Python.
///     frozen "Rule", PyRule(Rule);
///     repr |rule| rule.to_string();
///     properties {
///         /// This property is the result of `Rule::level`.
///         level: u32;
///         target: &str = |rule| rule.target().as_str();
///     }
///
///     // The methods, as in a block with `#[pymethods]`.
/// }
/// ```
///
/// A `frozen` class cannot be changed, and equal objects have equal hashes. A `mutable` class can
/// only be compared.
macro_rules! class {
    ($(#[$meta:meta])* frozen $name:literal, $class:ident($rust:ty); $($content:tt)*) => {
        $(#[$meta])*
        #[pyo3::pyclass(
            module = "biodivine_sys.io_logical", name = $name, from_py_object, frozen, eq, hash
        )]
        #[derive(Debug, Clone, PartialEq, Eq, Hash)]
        pub struct $class {
            pub(crate) inner: $rust,
        }
        $crate::macros::class!(@content $class($rust); $($content)*);
    };
    ($(#[$meta:meta])* mutable $name:literal, $class:ident($rust:ty); $($content:tt)*) => {
        $(#[$meta])*
        #[pyo3::pyclass(module = "biodivine_sys.io_logical", name = $name, from_py_object, eq)]
        #[derive(Debug, Clone, PartialEq, Eq)]
        pub struct $class {
            pub(crate) inner: $rust,
        }
        $crate::macros::class!(@content $class($rust); $($content)*);
    };
    (
        @content $class:ident($rust:ty);
        repr |$value:ident| $repr:expr;
        properties {
            $($(#[$meta:meta])* $property:ident: $type:ty $(= |$it:ident| $result:expr)?;)*
        }
        $($methods:tt)*
    ) => {
        #[pyo3::pymethods]
        impl $class {
            $(
                $(#[$meta])*
                #[getter]
                fn $property(&self) -> $type {
                    $crate::macros::class!(@property self.inner, $property $(, $it, $result)?)
                }
            )*

            fn __repr__(&self) -> String {
                let $value = &self.inner;
                $repr
            }

            $($methods)*
        }

        impl $class {
            /// The Rust value of this object.
            #[must_use]
            pub fn rust_value(&self) -> &$rust {
                &self.inner
            }
        }

        impl From<$rust> for $class {
            fn from(inner: $rust) -> Self {
                Self { inner }
            }
        }

        impl From<$class> for $rust {
            fn from(object: $class) -> Self {
                object.inner
            }
        }
    };
    (@property $inner:expr, $property:ident) => {
        $inner.$property().into()
    };
    (@property $inner:expr, $property:ident, $it:ident, $result:expr) => {{
        let $it = &$inner;
        $result
    }};
}

/// Defines a Python enumeration with the same variants as a Rust one.
///
/// A Rust enumeration that is marked as `non_exhaustive` can have more variants in the future, so
/// its conversion to Python can fail.
macro_rules! enumeration {
    (
        $(#[$meta:meta])* $name:literal, $class:ident($rust:ty)
        { $($(#[$variant_meta:meta])* $variant:ident),+ $(,)? }
    ) => {
        $crate::macros::enumeration!(
            @class $(#[$meta])* $name, $class { $($(#[$variant_meta])* $variant),+ }
        );

        impl From<$rust> for $class {
            fn from(value: $rust) -> Self {
                match value {
                    $(<$rust>::$variant => $class::$variant),+
                }
            }
        }

        impl From<$class> for $rust {
            fn from(value: $class) -> Self {
                match value {
                    $($class::$variant => <$rust>::$variant),+
                }
            }
        }
    };
    (
        $(#[$meta:meta])* non_exhaustive $name:literal, $class:ident($rust:ty)
        { $($(#[$variant_meta:meta])* $variant:ident),+ $(,)? }
    ) => {
        $crate::macros::enumeration!(
            @class $(#[$meta])* $name, $class { $($(#[$variant_meta])* $variant),+ }
        );

        impl TryFrom<$rust> for $class {
            type Error = pyo3::PyErr;

            fn try_from(value: $rust) -> pyo3::PyResult<Self> {
                match value {
                    $(<$rust>::$variant => Ok($class::$variant),)+
                    other => Err(pyo3::exceptions::PyNotImplementedError::new_err(format!(
                        "the bindings do not support the value `{other:?}`"
                    ))),
                }
            }
        }
    };
    (@class $(#[$meta:meta])* $name:literal, $class:ident
        { $($(#[$variant_meta:meta])* $variant:ident),+ }
    ) => {
        $(#[$meta])*
        #[pyo3::pyclass(
            module = "biodivine_sys.io_logical", name = $name, from_py_object, frozen, eq, hash
        )]
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
        pub enum $class {
            $($(#[$variant_meta])* $variant),+
        }
    };
}

/// Defines the Rust type for objects of several Python classes, which is converted from and to an
/// enumeration of a library.
///
/// Python code does not see this type, only the objects. The enumeration can have more variants in
/// the future, so its conversion to Python can fail.
macro_rules! items {
    (
        $(#[$meta:meta])* $items:ident($rust:ident)
        { $($(#[$variant_meta:meta])* $variant:ident($class:ty)),+ $(,)? }
    ) => {
        $(#[$meta])*
        #[derive(Debug, pyo3::FromPyObject, pyo3::IntoPyObject)]
        pub enum $items {
            $($(#[$variant_meta])* $variant($class)),+
        }

        impl From<$items> for $rust {
            fn from(item: $items) -> Self {
                match item {
                    $($items::$variant(object) => $rust::$variant(object.into())),+
                }
            }
        }

        impl TryFrom<$rust> for $items {
            type Error = pyo3::PyErr;

            fn try_from(item: $rust) -> pyo3::PyResult<Self> {
                match item {
                    $($rust::$variant(value) => Ok($items::$variant(value.into())),)+
                    other => Err(pyo3::exceptions::PyNotImplementedError::new_err(format!(
                        "the bindings do not support the item {other:?}"
                    ))),
                }
            }
        }
    };
}

pub(crate) use class;
pub(crate) use enumeration;
pub(crate) use items;

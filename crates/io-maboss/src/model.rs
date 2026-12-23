use crate::config::RunConfigModel;
use crate::error::ModelError;
use crate::network::BndModel;
use biodivine_lib_io_core::{Diagnostic, ParseError, Parsed, Severity, Span, TextInput};
use std::collections::HashSet;

const NETWORK_EXTENSION: &str = ".bnd";
const CONFIG_EXTENSION: &str = ".cfg";

/// A model with all its files: a `.bnd` file, and any number of `.cfg` files.
///
/// The files are given as pairs of a name and a text, so the model does not depend on a file
/// system.
///
/// ```
/// use biodivine_lib_io_maboss::MaBoSSModel;
///
/// let files = [
///     ("model.bnd", "node A {\n  rate_up = $up;\n}\n"),
///     ("model.cfg", "$up = 0.5;\n"),
/// ];
/// let model = MaBoSSModel::read_parts(files).expect("valid").into_value();
/// let (name, config) = model.configs().next().expect("there is one");
/// assert_eq!(name, "model.cfg");
///
/// let parameters = config.parameter_values().expect("all values are known");
/// assert!(model.network().derive_functions(&parameters).is_ok());
/// assert_eq!(model.write_parts()[1], ("model.cfg".to_owned(), "$up = 0.5;\n".to_owned()));
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct MaBoSSModel {
    network_name: String,
    network: BndModel,
    configs: Vec<(String, RunConfigModel)>,
}

impl MaBoSSModel {
    /// Creates a model with a network and without configurations.
    ///
    /// # Errors
    ///
    /// Returns [`ModelError::InvalidFileName`] when the name does not end with `.bnd`.
    pub fn new(network_name: impl Into<String>, network: BndModel) -> Result<Self, ModelError> {
        let name = network_name.into();
        if !has_extension(&name, NETWORK_EXTENSION) {
            let extension = NETWORK_EXTENSION;
            return Err(ModelError::InvalidFileName { name, extension });
        }
        Ok(Self {
            network_name: name,
            network,
            configs: Vec::new(),
        })
    }

    /// Parses the files of a model. Each file is a pair of a name and a text.
    ///
    /// # Errors
    ///
    /// Returns a [`ParseError`] with the problems of all files. Each message starts with the name
    /// of the file. In addition to the codes for the content of the files, there are
    /// `missing-bnd-part`, `multiple-bnd-parts`, and `unexpected-part` for a file with another
    /// extension or with the same name as another file.
    pub fn read_parts<N: AsRef<str>, T: AsRef<str>>(
        parts: impl IntoIterator<Item = (N, T)>,
    ) -> Result<Parsed<Self>, ParseError> {
        let mut problems = Vec::new();
        let mut network_files = 0;
        let mut network = None;
        let mut configs = Vec::new();
        let mut config_names = HashSet::new();
        for (name, text) in parts {
            let (name, text) = (name.as_ref(), text.as_ref());
            let result = if has_extension(name, NETWORK_EXTENSION) {
                network_files += 1;
                BndModel::parse(text).map(|parsed| {
                    network = Some((name.to_owned(), parsed.into_value()));
                })
            } else if has_extension(name, CONFIG_EXTENSION) && config_names.insert(name.to_owned())
            {
                RunConfigModel::parse(text).map(|parsed| {
                    configs.push((name.to_owned(), parsed.into_value()));
                })
            } else {
                let message = "expected a `.bnd` file, or a `.cfg` file with another name";
                Err(ParseError::single(file_problem("unexpected-part", message)))
            };
            if let Err(error) = result {
                problems.extend(error.diagnostics().iter().map(|problem| {
                    let message = format!("{name}: {}", problem.message());
                    let (span, position) = (problem.span(), problem.position());
                    Diagnostic::new(problem.code(), problem.severity(), span, position, message)
                }));
            }
        }
        if network_files > 1 {
            let message = format!("expected one `.bnd` file, found {network_files}");
            problems.push(file_problem("multiple-bnd-parts", message));
        }
        if network_files == 0 {
            let message = "there is no `.bnd` file, which contains the network";
            problems.push(file_problem("missing-bnd-part", message));
        }
        // Without a network, there is at least one problem, so the default is never returned.
        let (network_name, network) = network.unwrap_or_default();
        let model = Self {
            network_name,
            network,
            configs,
        };
        Parsed::from_diagnostics(model, problems)
    }

    /// The names and texts of all files. The first one is the network.
    pub fn write_parts(&self) -> Vec<(String, String)> {
        let network = (self.network_name.clone(), self.network.to_string());
        let configs = self.configs.iter();
        let configs = configs.map(|(name, config)| (name.clone(), config.to_string()));
        std::iter::once(network).chain(configs).collect()
    }

    /// The name of the `.bnd` file.
    pub fn network_name(&self) -> &str {
        &self.network_name
    }

    /// The network.
    pub fn network(&self) -> &BndModel {
        &self.network
    }

    /// The network, for changes.
    pub fn network_mut(&mut self) -> &mut BndModel {
        &mut self.network
    }

    /// The names and contents of the `.cfg` files, in the order in which they were added.
    pub fn configs(&self) -> impl Iterator<Item = (&str, &RunConfigModel)> {
        let configs = self.configs.iter();
        configs.map(|(name, config)| (name.as_str(), config))
    }

    /// The content of the `.cfg` file with the given name, for changes.
    pub fn config_mut(&mut self, name: &str) -> Option<&mut RunConfigModel> {
        let mut configs = self.configs.iter_mut();
        let (_, config) = configs.find(|(other, _)| other == name)?;
        Some(config)
    }

    /// Adds a `.cfg` file.
    ///
    /// # Errors
    ///
    /// Returns [`ModelError::InvalidFileName`] when the name does not end with `.cfg`, or the model
    /// already has a file with this name.
    pub fn add_config(
        &mut self,
        name: impl Into<String>,
        config: RunConfigModel,
    ) -> Result<(), ModelError> {
        let name = name.into();
        let is_unique = self.configs().all(|(other, _)| other != name);
        if !is_unique || !has_extension(&name, CONFIG_EXTENSION) {
            let extension = CONFIG_EXTENSION;
            return Err(ModelError::InvalidFileName { name, extension });
        }
        self.configs.push((name, config));
        Ok(())
    }
}

/// Whether a file has the given extension, in upper or lower case.
fn has_extension(name: &str, extension: &str) -> bool {
    name.to_ascii_lowercase().ends_with(extension)
}

/// A problem of a whole file.
fn file_problem(code: &str, message: impl Into<String>) -> Diagnostic {
    let empty = TextInput::new("");
    Diagnostic::at(&empty, code, Severity::Error, Span::new(0, 0), message)
}

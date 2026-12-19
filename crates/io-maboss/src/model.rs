//! The model of the format: a `.bnd` file and the `.cfg` files that go with it.

use std::str::FromStr;

use biodivine_lib_io_core::{Diagnostic, ParseError, Parsed, Severity, Span, TextInput};

use crate::bnd::BndModel;
use crate::runconfig::RunConfigModel;

/// One `.cfg` file of the model: its name and its content.
///
/// A MaBoSS model may come with more than one configuration file, and the reference
/// implementation runs the same network with each of them; the model keeps the files with the
/// names they were read from, so that writing gives the parts back under their names.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ConfigPart {
    name: String,
    config: RunConfigModel,
}

impl ConfigPart {
    /// A configuration file called `name`.
    pub fn new(name: impl Into<String>, config: RunConfigModel) -> Self {
        Self {
            name: name.into(),
            config,
        }
    }

    /// The name of the file, as the reading was given it.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// The configuration of the file.
    pub fn config(&self) -> &RunConfigModel {
        &self.config
    }

    /// The configuration of the file, mutably.
    pub fn config_mut(&mut self) -> &mut RunConfigModel {
        &mut self.config
    }
}

/// A MaBoSS model: a `.bnd` file — the network — and the `.cfg` files that go with it, the run
/// configurations of the simulation.
///
/// The `.bnd` file is the model; the configurations are optional and several may come with one
/// network. Reading and writing work on the parts the caller holds — the multi-file form of the
/// format — with [`MaBoSSModel::read_parts`] and [`MaBoSSModel::write_parts`]; nothing here
/// touches the file system, and [`std::str::FromStr`] reads the single-`.bnd` case.
///
/// # Example
///
/// ```
/// use biodivine_lib_io_maboss::{MaBoSSModel, RunConfigModel};
///
/// let bnd = "\
/// node A {
///     rate_up = @logic ? $rate : 0;
///     rate_down = @logic ? 0 : $rate;
/// }
/// ";
/// let cfg = "A.istate = 1;\n$rate = 2;\n";
/// let model = MaBoSSModel::read_parts([
///     ("model.bnd".to_owned(), bnd.to_owned()),
///     ("model.cfg".to_owned(), cfg.to_owned()),
/// ])
/// .expect("the parts are valid")
/// .into_value();
/// assert_eq!(model.configs().len(), 1);
///
/// let written = model.write_parts();
/// assert_eq!(
///     MaBoSSModel::read_parts(written)
///         .expect("the writing parses back")
///         .into_value(),
///     model
/// );
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default)]
pub struct MaBoSSModel {
    network: BndModel,
    network_name: String,
    configs: Vec<ConfigPart>,
}

impl MaBoSSModel {
    /// An empty model: a `.bnd` file with no declarations and no configurations.
    pub fn new() -> Self {
        Self {
            network: BndModel::new(),
            network_name: String::new(),
            configs: Vec::new(),
        }
    }

    /// Reads a model from the parts the caller holds: pairs of `(name, text)`, one of them the
    /// `.bnd` file and any number of them `.cfg` files. The name of a part decides which it is:
    /// the part whose name ends in `.bnd` (in any case) is the network, the ones ending in
    /// `.cfg` are configurations; any other name is the `unexpected-part` diagnostic.
    ///
    /// This is the reading of the multi-file form: no file system access, the same model, the
    /// same diagnostics and the same preserved content as reading the files one by one.
    ///
    /// # Errors
    ///
    /// Returns a [`ParseError`] holding every diagnostic of every part, and the problems of the
    /// parts themselves: `missing-bnd-part` when no part is the network, `multiple-bnd-parts`
    /// when more than one is, `unexpected-part` for a name that is neither.
    pub fn read_parts(
        parts: impl IntoIterator<Item = (String, String)>,
    ) -> Result<Parsed<Self>, ParseError> {
        let mut errors: Vec<Diagnostic> = Vec::new();
        let mut network: Option<(String, BndModel)> = None;
        let mut configs: Vec<ConfigPart> = Vec::new();

        for (name, text) in parts {
            let lower = name.to_ascii_lowercase();
            if lower.ends_with(".bnd") {
                if network.is_some() {
                    errors.push(diagnostic(
                        &text,
                        "multiple-bnd-parts",
                        "a MaBoSS model holds one .bnd file; this part is a second one",
                    ));
                    continue;
                }
                match BndModel::parse(&text) {
                    Ok(parsed) => {
                        network = Some((name, parsed.into_value()));
                    }
                    Err(error) => errors.extend(error.diagnostics().iter().cloned()),
                }
            } else if lower.ends_with(".cfg") {
                match RunConfigModel::parse(&text) {
                    Ok(parsed) => configs.push(ConfigPart::new(name, parsed.into_value())),
                    Err(error) => errors.extend(error.diagnostics().iter().cloned()),
                }
            } else {
                errors.push(diagnostic(
                    &text,
                    "unexpected-part",
                    "a part of a MaBoSS model is a .bnd file or a .cfg file; this name is \
                     neither",
                ));
            }
        }

        if network.is_none() {
            errors.push(diagnostic(
                "",
                "missing-bnd-part",
                "a MaBoSS model holds one .bnd file, the network; the parts hold none",
            ));
        }

        if !errors.is_empty() {
            return Err(ParseError::new(errors).expect("at least one diagnostic"));
        }
        let (network_name, network) = network.expect("checked above");
        Ok(Parsed::new(
            Self {
                network,
                network_name,
                configs,
            },
            Vec::new(),
        ))
    }

    /// Writes the model as the parts the caller asked for: the `.bnd` file under its name and
    /// every configuration under its name, in the order they were read. A model that was not read
    /// from parts writes its `.bnd` file as `model.bnd`.
    pub fn write_parts(&self) -> Vec<(String, String)> {
        let mut parts = Vec::with_capacity(self.configs.len() + 1);
        let name = if self.network_name.is_empty() {
            DEFAULT_NETWORK_NAME
        } else {
            &self.network_name
        };
        parts.push((name.to_owned(), self.network.to_string()));
        for config in &self.configs {
            parts.push((config.name.clone(), config.config.to_string()));
        }
        parts
    }

    /// The network: the `.bnd` file of the model.
    pub fn network(&self) -> &BndModel {
        &self.network
    }

    /// The network, mutably.
    pub fn network_mut(&mut self) -> &mut BndModel {
        &mut self.network
    }

    /// Replaces the network of the model.
    ///
    /// The name the `.bnd` part was read from stays: it names the part in the archive, and the
    /// replacement is written to the same part.
    pub fn set_network(&mut self, network: BndModel) {
        self.network = network;
    }

    /// The name the `.bnd` part was read from, empty for a model that was not read from parts.
    pub fn network_name(&self) -> &str {
        &self.network_name
    }

    /// The configuration files, in the order they were read.
    pub fn configs(&self) -> &[ConfigPart] {
        &self.configs
    }

    /// Appends a configuration file to the model.
    pub fn add_config(&mut self, config: ConfigPart) {
        self.configs.push(config);
    }
}

impl FromStr for MaBoSSModel {
    type Err = ParseError;

    /// Reads a model from the text of a single `.bnd` file, with no configurations: the
    /// single-file case of the format. See [`MaBoSSModel::read_parts`] for the multi-file form.
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Ok(Self {
            network: BndModel::from_str(s)?,
            network_name: String::new(),
            configs: Vec::new(),
        })
    }
}

/// The name a written `.bnd` part takes when the model was not read from parts under a name.
const DEFAULT_NETWORK_NAME: &str = "model.bnd";

/// One diagnostic about the parts themselves, without a position in any of them.
fn diagnostic(text: &str, code: &str, message: &str) -> Diagnostic {
    let input = TextInput::new(text);
    Diagnostic::new(
        code,
        Severity::Error,
        Span::new(0, 0),
        input.position(0),
        message,
    )
}

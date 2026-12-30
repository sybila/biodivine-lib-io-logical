use std::path::Path;

/// A file format of logical models. Use it to find out which library can read a file.
///
/// The format is mainly recognized by the content of the file, because the extension can be missing
/// or wrong. This only looks at typical parts of the content, so the file can still have errors.
///
/// # Example
///
/// ```
/// use biodivine_lib_io_logical::ModelFormat;
/// use std::path::Path;
///
/// let content = b"# A toggle.\na* = not b\nb* = not a\n";
/// let path = Path::new("model.txt");
/// assert_eq!(ModelFormat::detect(path, content), Some(ModelFormat::Booleannet));
///
/// // The content does not say anything here, so the extension decides.
/// let path = Path::new("model.bnet");
/// assert_eq!(ModelFormat::detect(path, b"# Nothing yet.\n"), Some(ModelFormat::Bnet));
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[non_exhaustive]
pub enum ModelFormat {
    /// The `.aeon` format. The content starts with a regulation (`a -> b`) or an update function
    /// (`$a: b`).
    Aeon,
    /// The `.bnet` format. The content starts with the header `targets, factors`.
    Bnet,
    /// The BooleanNet format (`.booleannet` or `.booleannet.txt`). The content starts with a rule
    /// (`a* = b`) or an initial value (`a = True`).
    Booleannet,
    /// The network of a MaBoSS model (`.bnd`). The content starts with a node (`node a {`). The
    /// configuration (`.cfg`) is not a model, so it is not recognized.
    MaBoSS,
    /// The TabularQual format: an Excel workbook (`.xlsx`), or a CSV file with the name of a sheet,
    /// for example `Toy_Species.csv`. The content of CSV files is not recognized. The sheets of a
    /// workbook are not checked, so any workbook is recognized.
    TabularQual,
    /// The GINsim format: an archive (`.zginml`) with a `.ginml` document, or only the document.
    Ginsim,
    /// SBML (`.sbml` or `.xml`). The content is an XML document with the root element `sbml`.
    Sbml,
    /// The format of BioModelAnalyzer (`.bma.json`): a JSON object with the keys `Model` and
    /// `Variables`, or an XML document with the root element `Model`, `AnalysisInput` or `BMA`.
    Bma,
}

impl ModelFormat {
    /// Recognizes the format of a file by its content, and by its path when the content does not
    /// say anything.
    pub fn detect(path: impl AsRef<Path>, content: &[u8]) -> Option<Self> {
        Self::from_content(content).or_else(|| Self::from_path(path))
    }

    /// Recognizes a format by the name of the file. Upper and lower case letters are the same.
    pub fn from_path(path: impl AsRef<Path>) -> Option<Self> {
        let name = path.as_ref().file_name()?.to_string_lossy().to_lowercase();
        let (stem, extension) = name.rsplit_once('.')?;
        match extension {
            "aeon" => Some(Self::Aeon),
            "bnet" => Some(Self::Bnet),
            "booleannet" => Some(Self::Booleannet),
            "txt" if stem.ends_with(".booleannet") => Some(Self::Booleannet),
            "bnd" => Some(Self::MaBoSS),
            "xlsx" => Some(Self::TabularQual),
            "csv" => {
                let sheet = stem.rsplit('_').next()?;
                let is_known = ["model", "species", "transitions", "interactions"].contains(&sheet);
                is_known.then_some(Self::TabularQual)
            }
            "zginml" | "ginml" => Some(Self::Ginsim),
            "sbml" | "xml" => Some(Self::Sbml),
            "json" if stem.ends_with(".bma") => Some(Self::Bma),
            _ => None,
        }
    }

    /// Recognizes a format by the content of the file.
    pub fn from_content(content: &[u8]) -> Option<Self> {
        if content.starts_with(b"PK\x03\x04") {
            // The names of the files in a ZIP archive are not compressed.
            let contains = |name: &[u8]| content.windows(name.len()).any(|part| part == name);
            return if contains(b".ginml") {
                Some(Self::Ginsim)
            } else {
                contains(b"xl/workbook.xml").then_some(Self::TabularQual)
            };
        }
        let text = std::str::from_utf8(content).ok()?;
        let text = text.strip_prefix('\u{FEFF}').unwrap_or(text).trim_start();
        if text.starts_with('{') {
            let is_bma = text.contains("\"Model\"") && text.contains("\"Variables\"");
            return is_bma.then_some(Self::Bma);
        }
        if text.starts_with('<') {
            return match root_element(text)? {
                "sbml" => Some(Self::Sbml),
                "gxl" => Some(Self::Ginsim),
                "Model" | "AnalysisInput" | "BMA" => Some(Self::Bma),
                _ => None,
            };
        }
        Self::from_first_line(skip_comments(text)?.lines().next()?)
    }

    /// Recognizes the formats that consist of lines.
    fn from_first_line(line: &str) -> Option<Self> {
        let line = line.split('#').next()?.trim();
        let mut columns = line.split(',').map(str::trim);
        if columns.next()?.eq_ignore_ascii_case("targets") && columns.next().is_some() {
            return Some(Self::Bnet);
        }
        let mut words = line.split_whitespace();
        let is_node = words.next()?.eq_ignore_ascii_case("node");
        if is_node
            && words
                .next()
                .is_some_and(|name| !name.starts_with(['=', '*', '-']))
        {
            return Some(Self::MaBoSS);
        }
        if line.starts_with('$') {
            // The function can contain `=>`. The parameters of MaBoSS, such as `$a = 1;`, are not a
            // model.
            let end = line.find([':', '='])?;
            return line[end..].starts_with(':').then_some(Self::Aeon);
        }
        if let Some((left, right)) = line.split_once('=') {
            let value = right.rsplit('=').next()?.trim();
            let is_value = matches!(value, "True" | "False" | "Random");
            let is_rule = left.trim_end().ends_with('*');
            return (is_rule || is_value).then_some(Self::Booleannet);
        }
        let is_regulation = ["->", "-|", "-?"].iter().any(|sign| line.contains(sign));
        is_regulation.then_some(Self::Aeon)
    }
}

/// Skips the comments of all formats that consist of lines, and empty lines.
fn skip_comments(mut text: &str) -> Option<&str> {
    loop {
        text = text.trim_start();
        let (start, end) = if text.starts_with('#') || text.starts_with("//") {
            ("", "\n")
        } else if text.starts_with("/*") {
            ("/*", "*/")
        } else {
            return Some(text);
        };
        text = text[start.len()..].split_once(end)?.1;
    }
}

/// The name of the root element of an XML document, without a prefix.
fn root_element(mut text: &str) -> Option<&str> {
    loop {
        text = text.split_once('<')?.1;
        let (start, end) = if text.starts_with('?') {
            ("?", "?>")
        } else if text.starts_with("!--") {
            ("!--", "-->")
        } else if text.starts_with('!') {
            ("!", ">")
        } else {
            break;
        };
        text = text[start.len()..].split_once(end)?.1;
    }
    let name = text
        .split(|c: char| c.is_whitespace() || matches!(c, '>' | '/'))
        .next()?;
    name.rsplit(':').next()
}

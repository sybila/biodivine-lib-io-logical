use std::fmt::{self, Display};

/// How the operands of a binary operator group when it appears several times in a row.
///
/// ```
/// use biodivine_lib_io_core::Associativity;
///
/// // With a right-associative operator, `a => b => c` groups as `a => (b => c)`.
/// assert_eq!(Associativity::Right.to_string(), "right-associative");
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Associativity {
    /// `a - b - c` groups as `(a - b) - c`.
    Left,
    /// `a => b => c` groups as `a => (b => c)`.
    #[default]
    Right,
    /// `a < b < c` is not valid; the operands of one occurrence may not be combined with
    /// another occurrence at the same precedence without parentheses.
    NonAssociative,
}

impl Display for Associativity {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Associativity::Left => f.write_str("left-associative"),
            Associativity::Right => f.write_str("right-associative"),
            Associativity::NonAssociative => f.write_str("non-associative"),
        }
    }
}

/// How many operands an operator takes, and where they are written.
///
/// ```
/// use biodivine_lib_io_core::OperatorKind;
///
/// assert_eq!(OperatorKind::Prefix.to_string(), "prefix");
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum OperatorKind {
    /// One operand after the symbol, as in `!a`.
    Prefix,
    /// One operand on each side, as in `a => b`.
    Binary,
    /// Two or more operands with the symbol between them, as in `a & b & c`. The grouping of the
    /// operands has no effect on the value.
    Nary,
}

impl Display for OperatorKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            OperatorKind::Prefix => f.write_str("prefix"),
            OperatorKind::Binary => f.write_str("binary"),
            OperatorKind::Nary => f.write_str("n-ary"),
        }
    }
}

/// One operator of a [`Dialect`]: its symbol, how tightly it binds and how repeated uses group.
///
/// A **larger precedence binds tighter**: in `a & b ^ c` with `^` binding tighter than `&`, the
/// `^` applies first. Precedences are small numbers chosen by whoever defines the dialect; only
/// their relative order matters.
///
/// ```
/// use biodivine_lib_io_core::{Associativity, Operator, OperatorKind};
///
/// let and = Operator::nary("&", 2);
/// assert_eq!(and.symbol(), "&");
/// assert_eq!(and.precedence(), 2);
/// assert_eq!(and.kind(), OperatorKind::Nary);
///
/// let implies = Operator::binary("=>", 1, Associativity::Right);
/// assert_eq!(implies.kind(), OperatorKind::Binary);
///
/// let not = Operator::prefix("!", 3).with_alias("not");
/// assert_eq!(not.kind(), OperatorKind::Prefix);
/// assert_eq!(not.aliases(), ["not"]);
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Operator {
    symbol: String,
    aliases: Vec<String>,
    precedence: u8,
    kind: OperatorKind,
    associativity: Associativity,
}

impl Operator {
    /// An operator written `symbol` that takes two or more operands, with the given precedence
    /// (larger binds tighter). Use it for "and" and "or", whose operands can be grouped in any way
    /// without changing the value.
    pub fn nary(symbol: impl Into<String>, precedence: u8) -> Self {
        Self {
            symbol: symbol.into(),
            aliases: Vec::new(),
            precedence,
            kind: OperatorKind::Nary,
            associativity: Associativity::Left,
        }
    }

    /// A binary operator written `symbol`, with the given precedence (larger binds tighter)
    /// and associativity.
    pub fn binary(symbol: impl Into<String>, precedence: u8, associativity: Associativity) -> Self {
        Self {
            symbol: symbol.into(),
            aliases: Vec::new(),
            precedence,
            kind: OperatorKind::Binary,
            associativity,
        }
    }

    /// A prefix operator written `symbol`, with the given precedence (larger binds tighter).
    /// Its operand is the expression that follows it; a prefix operator binds at least as
    /// tightly as an infix operator of the same precedence.
    pub fn prefix(symbol: impl Into<String>, precedence: u8) -> Self {
        Self {
            symbol: symbol.into(),
            aliases: Vec::new(),
            precedence,
            kind: OperatorKind::Prefix,
            associativity: Associativity::Right,
        }
    }

    /// Adds another way to write the operator, where upper and lower case letters are the same.
    ///
    /// The parser accepts the alias, but the expression always contains [`Operator::symbol`], and
    /// so the printer writes the symbol.
    ///
    /// ```
    /// use biodivine_lib_io_core::{Dialect, Operator, parse_expression};
    ///
    /// let dialect = Dialect::builder()
    ///     .with_operator(Operator::nary("&", 1).with_alias("&&").with_alias("and"))
    ///     .build()
    ///     .expect("valid");
    /// let parsed = parse_expression(&dialect, "a && b AND c").expect("valid");
    /// assert_eq!(dialect.print_expression(parsed.value()), "a & b & c");
    /// ```
    pub fn with_alias(mut self, alias: impl Into<String>) -> Self {
        self.aliases.push(alias.into());
        self
    }

    /// The text of the operator, as it appears in expressions and as the printer writes it.
    pub fn symbol(&self) -> &str {
        &self.symbol
    }

    /// The other ways to write the operator, in the order they were added.
    pub fn aliases(&self) -> &[String] {
        &self.aliases
    }

    /// Whether `text` is the symbol or an alias of the operator.
    fn is_written(&self, text: &str) -> bool {
        self.symbol == text
            || self
                .aliases
                .iter()
                .any(|alias| alias.eq_ignore_ascii_case(text))
    }

    /// The symbol and all aliases.
    fn spellings(&self) -> impl Iterator<Item = &str> {
        std::iter::once(&self.symbol)
            .chain(&self.aliases)
            .map(String::as_str)
    }

    /// How tightly the operator binds; a larger number binds tighter.
    pub fn precedence(&self) -> u8 {
        self.precedence
    }

    /// How many operands the operator takes.
    pub fn kind(&self) -> OperatorKind {
        self.kind
    }

    /// How repeated uses of the operator group, together with other operators of the same
    /// precedence. Always [`Associativity::Right`] for a prefix operator, whose single operand is
    /// the expression that follows it, and [`Associativity::Left`] for an n-ary operator.
    pub fn associativity(&self) -> Associativity {
        self.associativity
    }
}

/// A set of characters, described by data: explicit ranges plus two general properties.
///
/// A character is in the class when one of its ranges contains it, or when the class includes
/// [`CharClass::unicode_letters`] (or [`CharClass::unicode_digits`]) and the character is a
/// Unicode letter (or number).
///
/// ```
/// use biodivine_lib_io_core::CharClass;
///
/// let lower = CharClass::ascii_lowercase();
/// assert!(lower.contains('a'));
/// assert!(!lower.contains('A'));
///
/// let identifier_start = CharClass::ascii_letters().union(CharClass::underscore());
/// assert!(identifier_start.contains('_'));
/// assert!(CharClass::unicode_letters().contains('ω'));
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default)]
pub struct CharClass {
    ranges: Vec<(char, char)>,
    unicode_letters: bool,
    unicode_digits: bool,
}

impl CharClass {
    /// The empty class: it contains no character.
    pub fn empty() -> Self {
        Self::default()
    }

    /// The ASCII lower-case letters `a` to `z`.
    pub fn ascii_lowercase() -> Self {
        Self {
            ranges: vec![('a', 'z')],
            unicode_letters: false,
            unicode_digits: false,
        }
    }

    /// The ASCII upper-case letters `A` to `Z`.
    pub fn ascii_uppercase() -> Self {
        Self {
            ranges: vec![('A', 'Z')],
            unicode_letters: false,
            unicode_digits: false,
        }
    }

    /// The ASCII letters, upper and lower case.
    pub fn ascii_letters() -> Self {
        Self {
            ranges: vec![('A', 'Z'), ('a', 'z')],
            unicode_letters: false,
            unicode_digits: false,
        }
    }

    /// The ASCII digits `0` to `9`.
    pub fn ascii_digits() -> Self {
        Self {
            ranges: vec![('0', '9')],
            unicode_letters: false,
            unicode_digits: false,
        }
    }

    /// The underscore `_`.
    pub fn underscore() -> Self {
        Self {
            ranges: vec![('_', '_')],
            unicode_letters: false,
            unicode_digits: false,
        }
    }

    /// Every Unicode letter (`char::is_alphabetic`).
    pub fn unicode_letters() -> Self {
        Self {
            ranges: Vec::new(),
            unicode_letters: true,
            unicode_digits: false,
        }
    }

    /// Every Unicode number (`char::is_numeric`).
    pub fn unicode_digits() -> Self {
        Self {
            ranges: Vec::new(),
            unicode_letters: false,
            unicode_digits: true,
        }
    }

    /// The class containing the single character `c`.
    pub fn with_char(self, c: char) -> Self {
        self.union(Self {
            ranges: vec![(c, c)],
            unicode_letters: false,
            unicode_digits: false,
        })
    }

    /// The union of two classes: a character is in the result when it is in either.
    pub fn union(self, other: CharClass) -> Self {
        let mut ranges = self.ranges;
        ranges.extend(other.ranges);
        Self {
            ranges,
            unicode_letters: self.unicode_letters || other.unicode_letters,
            unicode_digits: self.unicode_digits || other.unicode_digits,
        }
    }

    /// Whether `c` is a member of the class.
    pub fn contains(&self, c: char) -> bool {
        self.ranges
            .iter()
            .any(|&(start, end)| start <= c && c <= end)
            || (self.unicode_letters && c.is_alphabetic())
            || (self.unicode_digits && c.is_numeric())
    }
}

/// How the identifiers of a [`Dialect`] are written.
///
/// An identifier starts with a character of the *first* class and continues with characters of
/// the *follow* class. Identifiers are case-sensitive.
///
/// ```
/// use biodivine_lib_io_core::{CharClass, IdentifierSpec};
///
/// // C-style identifiers: a letter or `_` first, then letters, digits or `_`.
/// let c_style = IdentifierSpec::default();
/// assert!(c_style.first().contains('_'));
/// assert!(c_style.follow().contains('7'));
///
/// // Identifiers may also start and continue with any Unicode letter.
/// let unicode = IdentifierSpec::new(
///     CharClass::ascii_letters().union(CharClass::underscore()).union(CharClass::unicode_letters()),
///     CharClass::ascii_letters()
///         .union(CharClass::underscore())
///         .union(CharClass::ascii_digits())
///         .union(CharClass::unicode_letters()),
/// );
/// assert!(unicode.first().contains('β'));
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct IdentifierSpec {
    first: CharClass,
    follow: CharClass,
}

impl IdentifierSpec {
    /// An identifier spec from the class of starting characters and the class of characters
    /// that may follow the first one.
    pub fn new(first: CharClass, follow: CharClass) -> Self {
        Self { first, follow }
    }

    /// The characters an identifier may start with.
    pub fn first(&self) -> &CharClass {
        &self.first
    }

    /// The characters an identifier may contain after its first character.
    pub fn follow(&self) -> &CharClass {
        &self.follow
    }

    /// Whether an identifier could contain whitespace or the punctuation `(`, `)` or `,`.
    fn has_separators(&self) -> bool {
        // The last whitespace character of Unicode is the ideographic space.
        ('\0'..='\u{3000}')
            .filter(|c| c.is_whitespace() || matches!(c, '(' | ')' | ','))
            .any(|c| self.first.contains(c) || self.follow.contains(c))
    }

    /// Whether `text` as a whole has the form of an identifier.
    ///
    /// ```
    /// use biodivine_lib_io_core::IdentifierSpec;
    ///
    /// let c_style = IdentifierSpec::default();
    /// assert!(c_style.matches("gene_1"));
    /// assert!(!c_style.matches("1_gene"));
    /// assert!(!c_style.matches(""));
    /// ```
    pub fn matches(&self, text: &str) -> bool {
        let mut chars = text.chars();
        chars.next().is_some_and(|c| self.first.contains(c))
            && chars.all(|c| self.follow.contains(c))
    }
}

impl Default for IdentifierSpec {
    /// C-style identifiers: an ASCII letter or `_` first, then ASCII letters, digits or `_`.
    fn default() -> Self {
        let first = CharClass::ascii_letters().union(CharClass::underscore());
        let follow = first.clone().union(CharClass::ascii_digits());
        Self { first, follow }
    }
}

/// Which numeric literals a [`Dialect`] allows.
///
/// ```
/// use biodivine_lib_io_core::NumberSpec;
///
/// // `Integer` accepts `0`, `42` and `007`, but not `1.5`.
/// // `Real` additionally accepts `1.5` and `1e-3`.
/// assert_eq!(NumberSpec::default(), NumberSpec::Integer);
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum NumberSpec {
    /// There are no numeric literals. A digit is valid only in an identifier.
    None,
    /// Unsigned integers: one or more ASCII digits, possibly with leading zeros.
    #[default]
    Integer,
    /// Integers, decimal fractions (`1.5`, `1.`, `.5`) and exponent forms (`1e-3`, `2.5E10`). The
    /// exponent sign is only part of the number when digits follow it; in `1e5` the whole text is
    /// one number, while `1e` is the number `1` followed by the identifier `e`.
    Real,
    /// Everything that [`NumberSpec::Real`] allows, and hexadecimal fractions as in the language C.
    /// These always have a binary exponent: `0x1.8p3` is the hexadecimal fraction `1.8`, which is
    /// 1.5, times 2 to the power of 3.
    RealOrHexadecimal,
}

/// A function that may be called in expressions of a [`Dialect`], with a fixed number of
/// arguments.
///
/// ```
/// use biodivine_lib_io_core::FunctionSpec;
///
/// let majority = FunctionSpec::new("maj", 3);
/// assert_eq!(majority.name(), "maj");
/// assert_eq!(majority.arity(), 3);
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct FunctionSpec {
    name: String,
    arity: usize,
}

impl FunctionSpec {
    /// A function written `name`, called with exactly `arity` arguments.
    pub fn new(name: impl Into<String>, arity: usize) -> Self {
        Self {
            name: name.into(),
            arity,
        }
    }

    /// The name of the function, as it is written before the opening parenthesis.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// The number of arguments the function takes.
    pub fn arity(&self) -> usize {
        self.arity
    }
}

/// Which function calls a [`Dialect`] allows, and which names and arities it knows.
///
/// Calls are written `name(arg, arg, ...)`: an identifier, the opening parenthesis, arguments
/// separated by commas and the closing parenthesis. Whether a call is valid at all, which names
/// may be called and with how many arguments is data of the dialect, so that a format crate can
/// describe its own calling conventions without any change to this library.
///
/// ```
/// use biodivine_lib_io_core::{CallSpec, FunctionSpec};
///
/// // A dialect with one fixed-arity function:
/// let calls = CallSpec::named([FunctionSpec::new("maj", 3)]);
/// assert!(calls.is_enabled());
/// assert_eq!(calls.functions().len(), 1);
/// assert!(!calls.allows_undeclared());
///
/// // A dialect where any name may be called with any number of arguments:
/// let calls = CallSpec::any();
/// assert!(calls.allows_undeclared());
///
/// // A dialect without calls: `(` only groups.
/// assert!(!CallSpec::none().is_enabled());
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct CallSpec {
    enabled: bool,
    undeclared_allowed: bool,
    functions: Vec<FunctionSpec>,
}

impl CallSpec {
    /// No calls at all: an identifier followed by `(` is not a call.
    pub fn none() -> Self {
        Self {
            enabled: false,
            undeclared_allowed: false,
            functions: Vec::new(),
        }
    }

    /// Any name may be called with any number of arguments; no name has a known arity.
    pub fn any() -> Self {
        Self {
            enabled: true,
            undeclared_allowed: true,
            functions: Vec::new(),
        }
    }

    /// Only the named functions may be called, each with exactly its declared number of
    /// arguments.
    pub fn named(functions: impl IntoIterator<Item = FunctionSpec>) -> Self {
        Self {
            enabled: true,
            undeclared_allowed: false,
            functions: functions.into_iter().collect(),
        }
    }

    /// Whether `name(args)` is a valid form at all in this dialect.
    pub fn is_enabled(&self) -> bool {
        self.enabled
    }

    /// Whether a name that is not among [`CallSpec::functions`] may still be called, with any
    /// number of arguments.
    pub fn allows_undeclared(&self) -> bool {
        self.undeclared_allowed
    }

    /// The functions with a known name and arity, in the order they were given.
    pub fn functions(&self) -> &[FunctionSpec] {
        &self.functions
    }

    /// The declared function with the name `name`, if there is one.
    pub fn find_function(&self, name: &str) -> Option<&FunctionSpec> {
        self.functions.iter().find(|f| f.name == name)
    }
}

impl Default for CallSpec {
    fn default() -> Self {
        Self::none()
    }
}

/// The expression rules of one format: its operators and how they group, how its identifiers
/// and numeric literals are written, and which function calls it knows.
///
/// A dialect is pure data. A format crate describes its expressions completely with the builder,
/// and the tokenizer, parser and printer of this library then follow that description; nothing
/// about any particular format is hard-coded here, and adding a format needs no change to this
/// library.
///
/// # Example
///
/// ```
/// use biodivine_lib_io_core::{Associativity, Dialect, Operator, parse_expression};
///
/// // `^` binds tighter than `&`, which binds tighter than `|`:
/// let dialect = Dialect::builder()
///     .with_operator(Operator::nary("|", 1))
///     .with_operator(Operator::nary("&", 2))
///     .with_operator(Operator::binary("^", 3, Associativity::Right))
///     .with_operator(Operator::prefix("!", 4))
///     .build()
///     .expect("the operators are valid");
///
/// let expression = parse_expression(&dialect, "a & b ^ c").expect("valid expression");
/// // `^` binds tighter, so it applies to `b` and `c`:
/// assert_eq!(
///     dialect.print_expression(expression.value()),
///     "a & b ^ c",
/// );
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Dialect {
    operators: Vec<Operator>,
    has_conditional: bool,
    identifier: IdentifierSpec,
    quoted_identifiers: bool,
    constants: Vec<String>,
    numbers: NumberSpec,
    calls: CallSpec,
}

impl Dialect {
    /// A builder for a dialect. The default describes C-style identifiers, integer literals and
    /// no function calls; add operators with [`DialectBuilder::with_operator`].
    pub fn builder() -> DialectBuilder {
        DialectBuilder::default()
    }

    /// The operators of the dialect, in the order they were added to the builder.
    pub fn operators(&self) -> &[Operator] {
        &self.operators
    }

    /// The prefix operator with the given symbol or alias, if the dialect defines one.
    pub fn prefix_operator(&self, symbol: &str) -> Option<&Operator> {
        self.operators
            .iter()
            .find(|op| op.kind == OperatorKind::Prefix && op.is_written(symbol))
    }

    /// The binary or n-ary operator with the given symbol or alias, if the dialect defines one.
    pub fn infix_operator(&self, symbol: &str) -> Option<&Operator> {
        self.operators
            .iter()
            .find(|op| op.kind != OperatorKind::Prefix && op.is_written(symbol))
    }

    /// Whether the dialect has the conditional operator `condition ? on_true : on_false`.
    pub fn has_conditional(&self) -> bool {
        self.has_conditional
    }

    /// How identifiers are written.
    pub fn identifier(&self) -> &IdentifierSpec {
        &self.identifier
    }

    /// Whether an identifier can also be any text in double quotes.
    pub fn has_quoted_identifiers(&self) -> bool {
        self.quoted_identifiers
    }

    /// The words that are literals and not identifiers, in the order they were given.
    pub fn constants(&self) -> &[String] {
        &self.constants
    }

    /// Whether `name` is read as an identifier when it is written without quotes.
    pub(crate) fn is_bare_identifier(&self, name: &str) -> bool {
        self.identifier.matches(name)
            && self.operator_length_at(name).is_none()
            && !self.constants.iter().any(|constant| constant == name)
    }

    /// Which numeric literals are allowed.
    pub fn numbers(&self) -> NumberSpec {
        self.numbers
    }

    /// Which function calls are allowed.
    pub fn calls(&self) -> &CallSpec {
        &self.calls
    }

    /// The length of the operator that `text` starts with: the longest one that matches. An operator
    /// that has the form of an identifier (`not`) does not match the start of a longer identifier
    /// (`notch`).
    pub(crate) fn operator_length_at(&self, text: &str) -> Option<usize> {
        if self.has_conditional && text.starts_with(['?', ':']) {
            return Some(1);
        }
        let matches = |operator: &Operator, length: usize| {
            text.get(..length).is_some_and(|symbol| {
                operator.is_written(symbol)
                    && (!text[length..].starts_with(|c| self.identifier.follow.contains(c))
                        || !self.identifier.matches(symbol))
            })
        };
        let lengths = self.operators.iter().flat_map(|operator| {
            let lengths = operator.spellings().map(str::len);
            lengths.filter(|length| matches(operator, *length))
        });
        lengths.max()
    }

    /// Prints `expression` in this dialect, with the parentheses that make the output parse back
    /// to the same expression. This holds for expressions that only use the operators, names,
    /// literals and calls of this dialect. Operators that bind more tightly than
    /// their context keep their operands bare; operands that would regroup without them are
    /// wrapped.
    ///
    /// ```
    /// use biodivine_lib_io_core::{Associativity, Dialect, Expression, Operator, Span, parse_expression};
    ///
    /// // `&` binds tighter than `^`:
    /// let dialect = Dialect::builder()
    ///     .with_operator(Operator::binary("^", 1, Associativity::Left))
    ///     .with_operator(Operator::nary("&", 2))
    ///     .build()
    ///     .expect("valid");
    ///
    /// // A grouping that the bare text cannot express: `^` binds more loosely than `&`, so
    /// // `(a ^ b) & c` needs its parentheses, while `a & b ^ c` needs none.
    /// let a = Expression::identifier("a", Span::new(0, 1));
    /// let b = Expression::identifier("b", Span::new(4, 5));
    /// let c = Expression::identifier("c", Span::new(8, 9));
    /// let grouped = Expression::nary("&", [Expression::infix(a, "^", b), c]).unwrap();
    /// assert_eq!(dialect.print_expression(&grouped), "(a ^ b) & c");
    ///
    /// // Parsing that text gives the same tree, and prints it back with the parentheses:
    /// let parsed = parse_expression(&dialect, "(a ^ b) & c").expect("valid").into_value();
    /// assert_eq!(parsed, grouped);
    /// assert_eq!(dialect.print_expression(&parsed), "(a ^ b) & c");
    ///
    /// // The bare text `a & b ^ c` parses without parentheses and prints the same:
    /// let bare = parse_expression(&dialect, "a & b ^ c").expect("valid").into_value();
    /// assert_eq!(dialect.print_expression(&bare), "a & b ^ c");
    /// ```
    pub fn print_expression(&self, expression: &crate::Expression) -> String {
        crate::printer::print(self, expression)
    }
}

/// Builds a [`Dialect`] from data. Every `with_*` method returns the builder, so the calls chain:
///
/// ```
/// use biodivine_lib_io_core::{Associativity, Dialect, NumberSpec, Operator};
///
/// let dialect = Dialect::builder()
///     .with_operator(Operator::binary(">", 1, Associativity::NonAssociative))
///     .with_operator(Operator::prefix("!", 2))
///     .with_numbers(NumberSpec::Real)
///     .build()
///     .expect("the dialect is valid");
/// assert_eq!(dialect.numbers(), NumberSpec::Real);
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct DialectBuilder {
    operators: Vec<Operator>,
    has_conditional: bool,
    identifier: IdentifierSpec,
    quoted_identifiers: bool,
    constants: Vec<String>,
    numbers: NumberSpec,
    calls: CallSpec,
}

impl DialectBuilder {
    /// Adds an operator to the dialect. Two operators of the same kind may not share a symbol; a
    /// symbol may not be empty, contain whitespace, or contain `(`, `)` or `,` (which are
    /// punctuation of the expression syntax itself). A binary and a prefix operator may share one
    /// (the minus of `a - b` and of `-a`), each with its own precedence. The same rules apply to
    /// aliases.
    ///
    /// Binary and n-ary operators with the same precedence must have the same associativity.
    pub fn with_operator(mut self, operator: Operator) -> Self {
        self.operators.push(operator);
        self
    }

    /// Adds the conditional operator `condition ? on_true : on_false`, which gives an
    /// [`Expression::Conditional`](crate::Expression::Conditional).
    ///
    /// It binds looser than all other operators, and `a ? b : c ? d : e` groups as
    /// `a ? b : (c ? d : e)`. The symbols of other operators cannot start with `?` or `:`.
    ///
    /// ```
    /// use biodivine_lib_io_core::{Dialect, Operator, parse_expression};
    ///
    /// let dialect = Dialect::builder()
    ///     .with_operator(Operator::nary("&", 1))
    ///     .with_conditional()
    ///     .build()
    ///     .expect("valid");
    /// let parsed = parse_expression(&dialect, "a & b ? (c) : (d ? e : f)").expect("valid");
    /// assert_eq!(dialect.print_expression(parsed.value()), "a & b ? c : d ? e : f");
    /// ```
    pub fn with_conditional(mut self) -> Self {
        self.has_conditional = true;
        self
    }

    /// How identifiers are written. Defaults to C-style identifiers.
    pub fn with_identifier_spec(mut self, identifier: IdentifierSpec) -> Self {
        self.identifier = identifier;
        self
    }

    /// Allows identifiers in double quotes, such as `"NF-kB (active)"`. They can contain every
    /// character except a double quote, and they are not empty.
    ///
    /// The quotes are not a part of the name in [`Expression::Identifier`]. The printer adds them
    /// to the names that need them.
    ///
    /// ```
    /// use biodivine_lib_io_core::{Dialect, Expression, Operator, parse_expression};
    ///
    /// let dialect = Dialect::builder()
    ///     .with_operator(Operator::nary("&", 1))
    ///     .with_quoted_identifiers()
    ///     .build()
    ///     .expect("valid");
    /// let parsed = parse_expression(&dialect, "\"a\" & \"b c\"").expect("valid").into_value();
    /// let names: Vec<_> = parsed.children().map(|child| match child {
    ///     Expression::Identifier { name, .. } => name.as_str(),
    ///     _ => unreachable!(),
    /// }).collect();
    /// assert_eq!(names, ["a", "b c"]);
    /// assert_eq!(dialect.print_expression(&parsed), "a & \"b c\"");
    /// ```
    ///
    /// [`Expression::Identifier`]: crate::Expression::Identifier
    pub fn with_quoted_identifiers(mut self) -> Self {
        self.quoted_identifiers = true;
        self
    }

    /// The words that are literals and not identifiers, such as `true` and `false`. They are
    /// case-sensitive, and each must have the form of an identifier. Defaults to none.
    ///
    /// ```
    /// use biodivine_lib_io_core::{Dialect, Expression, parse_expression};
    ///
    /// let dialect = Dialect::builder().with_constants(["true", "false"]).build().expect("valid");
    /// let parsed = parse_expression(&dialect, "true").expect("valid");
    /// assert!(matches!(parsed.value(), Expression::Literal { text, .. } if text == "true"));
    /// ```
    pub fn with_constants(
        mut self,
        constants: impl IntoIterator<Item = impl Into<String>>,
    ) -> Self {
        self.constants = constants.into_iter().map(Into::into).collect();
        self
    }

    /// Which numeric literals are allowed. Defaults to [`NumberSpec::Integer`].
    pub fn with_numbers(mut self, numbers: NumberSpec) -> Self {
        self.numbers = numbers;
        self
    }

    /// Which function calls are allowed. Defaults to [`CallSpec::none`].
    pub fn with_calls(mut self, calls: CallSpec) -> Self {
        self.calls = calls;
        self
    }

    /// Checks the collected data and builds the dialect.
    ///
    /// # Errors
    ///
    /// Returns a [`DialectError`] when two operators of the same kind share a symbol, when an
    /// operator symbol is empty, when an operator symbol or an identifier can contain whitespace
    /// or the punctuation `(`, `)` or `,`, when an operator symbol starts with `?` or `:` and the
    /// dialect has the conditional operator, or when two declared functions share a name or a name
    /// is not a valid identifier. The same holds for a double quote in a dialect with quoted
    /// identifiers, and for a constant that is not a valid identifier.
    pub fn build(self) -> Result<Dialect, DialectError> {
        let is_prefix = |operator: &Operator| operator.kind() == OperatorKind::Prefix;
        for (index, operator) in self.operators.iter().enumerate() {
            for symbol in operator.spellings() {
                if symbol.is_empty() {
                    return Err(DialectError::EmptyOperatorSymbol);
                }
                if symbol.contains(|c: char| c.is_whitespace() || matches!(c, '(' | ')' | ','))
                    || (self.has_conditional && symbol.starts_with(['?', ':']))
                    || (self.quoted_identifiers && symbol.contains('"'))
                {
                    return Err(DialectError::InvalidOperatorSymbol {
                        symbol: symbol.to_owned(),
                    });
                }
            }
            // A symbol can be a prefix operator and also an infix one (the minus of `-a` and of
            // `a - b`), but not twice in the same place.
            for other in &self.operators[..index] {
                let mut shared = operator.spellings().filter(|s| other.is_written(s));
                let mut shared_with_other = other.spellings().filter(|s| operator.is_written(s));
                if is_prefix(operator) == is_prefix(other)
                    && let Some(symbol) = shared.next().or_else(|| shared_with_other.next())
                {
                    return Err(DialectError::DuplicateOperatorSymbol {
                        symbol: symbol.to_owned(),
                    });
                }
            }
            let conflict = self.operators.iter().any(|other| {
                !is_prefix(operator)
                    && !is_prefix(other)
                    && other.precedence() == operator.precedence()
                    && other.associativity() != operator.associativity()
            });
            if conflict {
                return Err(DialectError::MixedAssociativity {
                    precedence: operator.precedence(),
                });
            }
        }

        let has_quotes =
            self.identifier.first.contains('"') || self.identifier.follow.contains('"');
        if self.identifier.has_separators() || (self.quoted_identifiers && has_quotes) {
            return Err(DialectError::InvalidIdentifierSpec);
        }
        for constant in &self.constants {
            let is_operator = self.operators.iter().any(|it| it.is_written(constant));
            if is_operator || !self.identifier.matches(constant) {
                return Err(DialectError::InvalidConstant {
                    constant: constant.clone(),
                });
            }
        }
        let mut seen_names: Vec<&str> = Vec::with_capacity(self.calls.functions.len());
        for function in &self.calls.functions {
            let is_operator = self
                .operators
                .iter()
                .any(|operator| operator.is_written(function.name()));
            if is_operator || !self.identifier.matches(function.name()) {
                return Err(DialectError::InvalidFunctionName {
                    name: function.name().to_owned(),
                });
            }
            if seen_names.contains(&function.name()) {
                return Err(DialectError::DuplicateFunctionName {
                    name: function.name().to_owned(),
                });
            }
            seen_names.push(function.name());
        }

        Ok(Dialect {
            operators: self.operators,
            has_conditional: self.has_conditional,
            identifier: self.identifier,
            quoted_identifiers: self.quoted_identifiers,
            constants: self.constants,
            numbers: self.numbers,
            calls: self.calls,
        })
    }
}

impl Default for DialectBuilder {
    fn default() -> Self {
        Self {
            operators: Vec::new(),
            has_conditional: false,
            identifier: IdentifierSpec::default(),
            quoted_identifiers: false,
            constants: Vec::new(),
            numbers: NumberSpec::Integer,
            calls: CallSpec::none(),
        }
    }
}

/// Why a [`DialectBuilder`] could not build a dialect.
///
/// ```
/// use biodivine_lib_io_core::{Associativity, Dialect, Operator};
///
/// let error = Dialect::builder()
///     .with_operator(Operator::binary("&", 1, Associativity::Right))
///     .with_operator(Operator::binary("&", 2, Associativity::Left))
///     .build()
///     .expect_err("`&` is declared twice");
/// assert!(error.to_string().contains("&"));
/// ```
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum DialectError {
    /// An operator was declared with an empty symbol.
    #[error("an operator has an empty symbol")]
    EmptyOperatorSymbol,
    /// An operator symbol contains whitespace or one of `(`, `)` or `,`, which are not
    /// available to operators. In a dialect with quoted identifiers, this includes `"`. In a
    /// dialect with the conditional operator, the symbol also cannot start with `?` or `:`.
    #[error("the operator symbol `{symbol}` contains whitespace, punctuation or quotes")]
    InvalidOperatorSymbol {
        /// The offending symbol.
        symbol: String,
    },
    /// Two operators of the same kind share a symbol, so a token could not be told apart. A
    /// binary and a prefix operator may share a symbol; each has its own precedence.
    #[error("the operator symbol `{symbol}` is declared more than once of the same kind")]
    DuplicateOperatorSymbol {
        /// The duplicated symbol.
        symbol: String,
    },
    /// Two operators have the same precedence and a different associativity, so an expression with
    /// both of them would have no clear grouping.
    #[error("the operators with precedence {precedence} do not have the same associativity")]
    MixedAssociativity {
        /// The precedence that the operators share.
        precedence: u8,
    },
    /// The identifiers can contain whitespace or one of `(`, `)` or `,`, which separate them. In a
    /// dialect with quoted identifiers, this includes `"`.
    #[error("an identifier without quotes cannot contain whitespace, punctuation or quotes")]
    InvalidIdentifierSpec,
    /// A constant is not an identifier of the dialect, or it is the symbol of an operator, so it
    /// would never be read as a constant.
    #[error("the constant `{constant}` is not a valid identifier")]
    InvalidConstant {
        /// The offending word.
        constant: String,
    },
    /// The name of a declared function is not an identifier of the dialect, or it is the symbol of
    /// an operator, so the function could never be called.
    #[error("the function name `{name}` is not a valid identifier")]
    InvalidFunctionName {
        /// The offending name.
        name: String,
    },
    /// Two declared functions share a name.
    #[error("the function `{name}` is declared more than once")]
    DuplicateFunctionName {
        /// The duplicated name.
        name: String,
    },
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn char_class_membership() {
        let c = CharClass::ascii_lowercase();
        assert!(c.contains('a'));
        assert!(!c.contains('A'));
        assert!(!c.contains('α'));
        let greek = CharClass::unicode_letters();
        assert!(greek.contains('α'));
        assert!(greek.contains('ω'));
        assert!(!greek.contains('7'));
        let both = CharClass::underscore().with_char('-');
        assert!(both.contains('_'));
        assert!(both.contains('-'));
        assert!(!both.contains('x'));
    }

    #[test]
    fn builder_rejects_bad_operators() {
        assert!(
            Dialect::builder()
                .with_operator(Operator::binary("", 1, Associativity::Left))
                .build()
                .is_err()
        );
        assert!(
            Dialect::builder()
                .with_operator(Operator::binary("(", 1, Associativity::Left))
                .build()
                .is_err()
        );
        assert!(
            Dialect::builder()
                .with_operator(Operator::binary("&", 1, Associativity::Left))
                .with_operator(Operator::nary("&", 2))
                .build()
                .is_err()
        );
        assert_eq!(
            Dialect::builder()
                .with_operator(Operator::nary("&", 1))
                .with_operator(Operator::binary("=>", 1, Associativity::Right))
                .build(),
            Err(DialectError::MixedAssociativity { precedence: 1 })
        );
        // A binary and a prefix operator may share a symbol — the minus of `a - b` and of `-a`;
        // each has its own precedence (see the tests of the printer).
        assert!(
            Dialect::builder()
                .with_operator(Operator::binary("-", 7, Associativity::Left))
                .with_operator(Operator::prefix("-", 9))
                .build()
                .is_ok()
        );
        assert!(
            Dialect::builder()
                .with_calls(CallSpec::named([
                    FunctionSpec::new("f", 1),
                    FunctionSpec::new("f", 2),
                ]))
                .build()
                .is_err()
        );
    }

    #[test]
    fn default_builder_is_c_style_with_integers_and_no_calls() {
        let dialect = Dialect::builder().build().expect("no operators to reject");
        assert_eq!(dialect.numbers(), NumberSpec::Integer);
        assert!(!dialect.calls().is_enabled());
        assert!(dialect.identifier().first().contains('_'));
        assert!(!dialect.identifier().first().contains('7'));
    }

    #[test]
    fn the_longest_operator_matches() {
        let dialect = Dialect::builder()
            .with_operator(Operator::binary(">", 1, Associativity::Left))
            .with_operator(Operator::binary(">=", 2, Associativity::Left).with_alias("geq"))
            .build()
            .expect("valid");
        let lengths = ["> 1", ">= 1", "GeQ 1", "geq1", "=>", ">β"];
        let lengths = lengths.map(|text| dialect.operator_length_at(text));
        let expected = [Some(1), Some(2), Some(3), None, None, Some(1)];
        assert_eq!(lengths, expected);
    }

    #[test]
    fn aliases_and_the_conditional_cannot_clash_with_other_operators() {
        let build = |other: Operator| {
            Dialect::builder()
                .with_operator(Operator::nary("&", 1).with_alias("and"))
                .with_operator(other)
                .with_conditional()
                .build()
        };
        assert!(build(Operator::prefix("!", 2).with_alias("and")).is_ok());
        for other in [
            Operator::nary("AND", 2),
            Operator::nary("|", 2).with_alias("&"),
            Operator::nary("|", 2).with_alias("And"),
        ] {
            let error = build(other).unwrap_err();
            assert!(matches!(
                error,
                DialectError::DuplicateOperatorSymbol { .. }
            ));
        }
        for symbol in [":", "?", ":=", "a b"] {
            let error = build(Operator::nary("|", 2).with_alias(symbol)).unwrap_err();
            assert!(matches!(error, DialectError::InvalidOperatorSymbol { .. }));
        }
        assert_eq!(
            build(Operator::nary("|", 2).with_alias("")),
            Err(DialectError::EmptyOperatorSymbol)
        );
        let function = CallSpec::named([FunctionSpec::new("And", 1)]);
        let builder = Dialect::builder().with_operator(Operator::nary("&", 1).with_alias("and"));
        let error = builder.with_calls(function).build().unwrap_err();
        assert!(matches!(error, DialectError::InvalidFunctionName { .. }));
    }

    #[test]
    fn an_identifier_cannot_contain_separators() {
        let build = |c: char| {
            let follow = CharClass::ascii_letters().with_char(c);
            Dialect::builder()
                .with_identifier_spec(IdentifierSpec::new(CharClass::ascii_letters(), follow))
                .build()
        };
        assert!(build('.').is_ok());
        for c in [' ', '\n', '\u{3000}', '(', ')', ','] {
            assert_eq!(build(c), Err(DialectError::InvalidIdentifierSpec));
        }
    }

    #[test]
    fn quotes_are_reserved_only_with_quoted_identifiers() {
        let operator = || Dialect::builder().with_operator(Operator::nary("\"", 1));
        assert!(operator().build().is_ok());
        assert!(matches!(
            operator().with_quoted_identifiers().build(),
            Err(DialectError::InvalidOperatorSymbol { .. })
        ));
        let letters = CharClass::ascii_letters();
        let spec = IdentifierSpec::new(letters.clone(), letters.clone().with_char('"'));
        let identifier = || Dialect::builder().with_identifier_spec(spec.clone());
        assert!(identifier().build().is_ok());
        let spec = IdentifierSpec::new(CharClass::ascii_letters().with_char('"'), letters.clone());
        let dialect = Dialect::builder().with_identifier_spec(spec).build();
        let dialect = dialect.expect("valid");
        let parsed = crate::parse_expression(&dialect, "\"a").expect("valid");
        assert_eq!(dialect.print_expression(parsed.value()), "\"a");
        assert_eq!(
            identifier().with_quoted_identifiers().build(),
            Err(DialectError::InvalidIdentifierSpec)
        );
    }

    #[test]
    fn a_constant_must_be_an_identifier() {
        let build = |constant: &str| {
            Dialect::builder()
                .with_operator(Operator::prefix("not", 1))
                .with_constants([constant])
                .build()
        };
        assert_eq!(build("true").expect("valid").constants(), ["true"]);
        for constant in ["", "a b", "1", "not"] {
            let error = DialectError::InvalidConstant {
                constant: constant.to_owned(),
            };
            assert_eq!(build(constant), Err(error));
        }
    }

    #[test]
    fn a_function_name_must_be_an_identifier() {
        let build = |name: &str| {
            Dialect::builder()
                .with_operator(Operator::prefix("not", 1))
                .with_calls(CallSpec::named([FunctionSpec::new(name, 1)]))
                .build()
        };
        assert!(build("maj_3").is_ok());
        for name in ["", "f g", "f(", "3f", "not"] {
            let error = DialectError::InvalidFunctionName {
                name: name.to_owned(),
            };
            assert_eq!(build(name), Err(error));
        }
    }
}

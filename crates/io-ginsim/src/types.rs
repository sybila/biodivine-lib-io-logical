//! The structured content of the `.ginml` document: the graph, its variables and edges, the two
//! kinds of rule, the annotations, the styles and the layout.
//!
//! The model uses the words of the GINsim format and gives the translation to the shared
//! vocabulary: a **node** is a *variable*, an **edge** is a *regulation* (its `effects` say the
//! sign per level of the source), a **parameter** entry and a **value** element are the two
//! *update function* encodings the format has — one names the incoming edges whose presence
//! selects a level, the other holds the Boolean or multi-valued *expression* of a level. The
//! document keeps the order of the file everywhere.

use crate::ignored::IgnoredElement;

/// The sign of a regulation: the four values the GINML format defines.
///
/// The format closes this set (the DTD of every GINML version lists exactly these four), so the
/// enum is not open.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Sign {
    /// The regulation activates its target.
    Positive,
    /// The regulation inhibits its target.
    Negative,
    /// The regulation both activates and inhibits.
    Dual,
    /// The sign of the regulation is not known.
    Unknown,
}

impl Sign {
    pub(crate) fn parse(text: &str) -> Option<Self> {
        match text {
            "positive" => Some(Self::Positive),
            "negative" => Some(Self::Negative),
            "dual" => Some(Self::Dual),
            "unknown" => Some(Self::Unknown),
            _ => None,
        }
    }

    /// The sign as the format spells it.
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Positive => "positive",
            Self::Negative => "negative",
            Self::Dual => "dual",
            Self::Unknown => "unknown",
        }
    }
}

impl std::fmt::Display for Sign {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

/// The `<graph>` element: the model itself.
///
/// `id` and `class` are the attributes of the element; `node_order` is the `nodeorder` attribute
/// as a list (the order GINsim draws and simulates the variables in); `variables` and `edges`
/// keep the document order of the `<node>` and `<edge>` elements; the styles are the named visual
/// definitions the document declares; `annotations` are the annotations of the graph itself.
/// `attributes` holds every attribute of the element as written, and `ignored` the child elements
/// the model does not interpret.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct GinmlGraph {
    pub(crate) id: String,
    pub(crate) class: Option<String>,
    pub(crate) node_order: Vec<String>,
    pub(crate) variables: Vec<Variable>,
    pub(crate) edges: Vec<Edge>,
    pub(crate) node_styles: Vec<Style>,
    pub(crate) edge_styles: Vec<Style>,
    pub(crate) annotations: Annotations,
    pub(crate) attributes: Vec<(String, String)>,
    pub(crate) ignored: Vec<IgnoredElement>,
}

impl GinmlGraph {
    /// The `id` of the graph element.
    pub fn id(&self) -> &str {
        &self.id
    }

    /// The `class` of the graph element (`regulatory` in every document of the corpus).
    pub fn class(&self) -> Option<&str> {
        self.class.as_deref()
    }

    /// The variables in the order the `nodeorder` attribute lists them (empty when the attribute
    /// is absent).
    pub fn node_order(&self) -> &[String] {
        &self.node_order
    }

    /// The variables, in document order.
    pub fn variables(&self) -> &[Variable] {
        &self.variables
    }

    /// The variable with this id, or [`None`].
    pub fn find_variable(&self, id: &str) -> Option<&Variable> {
        self.variables.iter().find(|v| v.id == id)
    }

    /// The edges, in document order.
    pub fn edges(&self) -> &[Edge] {
        &self.edges
    }

    /// The named node styles (`<nodestyle>` elements), in document order.
    pub fn node_styles(&self) -> &[Style] {
        &self.node_styles
    }

    /// The named edge styles (`<edgestyle>` elements), in document order.
    pub fn edge_styles(&self) -> &[Style] {
        &self.edge_styles
    }

    /// The annotations of the graph element.
    pub fn annotations(&self) -> &Annotations {
        &self.annotations
    }

    /// Every attribute of the `<graph>` element as written, in the order the reader keeps them.
    pub fn attributes(&self) -> &[(String, String)] {
        &self.attributes
    }

    /// The child elements of `<graph>` the model does not interpret, in document order.
    pub fn ignored(&self) -> &[IgnoredElement] {
        &self.ignored
    }
}

/// A `<node>` element: one variable of the model.
///
/// `id` keys the variable; `name` is its display name; `max_level` is the highest level it takes
/// (`maxvalue`, whose format default is 1); `base_value` is the `basevalue` attribute;
/// `is_input` is the `input="true"` attribute. The two kinds of update function are kept apart
/// and both in document order: `parameters` are the parameter entries (each naming the incoming
/// edges whose presence selects a level), `terms` are the expression rules (each a level and the
/// expressions that select it). `annotations`, `layout` and `attributes` are as on the node
/// element; `ignored` holds the child elements the model does not interpret.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Variable {
    pub(crate) id: String,
    pub(crate) name: Option<String>,
    pub(crate) max_level: u32,
    pub(crate) base_value: Option<u32>,
    pub(crate) is_input: bool,
    pub(crate) parameters: Vec<ParameterEntry>,
    pub(crate) terms: Vec<ExpressionTerm>,
    pub(crate) annotations: Annotations,
    pub(crate) layout: NodeLayout,
    pub(crate) attributes: Vec<(String, String)>,
    pub(crate) ignored: Vec<IgnoredElement>,
}

impl Variable {
    /// The id of the variable.
    pub fn id(&self) -> &str {
        &self.id
    }

    /// The display name of the variable (`name` attribute), when it has one.
    pub fn name(&self) -> Option<&str> {
        self.name.as_deref()
    }

    /// The highest level of the variable (`maxvalue` attribute; the format default is 1).
    pub fn max_level(&self) -> u32 {
        self.max_level
    }

    /// The `basevalue` attribute, when the element carries one.
    pub fn base_value(&self) -> Option<u32> {
        self.base_value
    }

    /// Whether the variable is an input (`input="true"`).
    pub fn is_input(&self) -> bool {
        self.is_input
    }

    /// The parameter entries of the variable, in document order: the parameter-based update
    /// function.
    pub fn parameters(&self) -> &[ParameterEntry] {
        &self.parameters
    }

    /// The expression rules of the variable, in document order: the expression-based update
    /// function.
    pub fn terms(&self) -> &[ExpressionTerm] {
        &self.terms
    }

    /// The annotations of the node.
    pub fn annotations(&self) -> &Annotations {
        &self.annotations
    }

    /// The layout of the node: its position and shape, in either of the two representations the
    /// format uses.
    pub fn layout(&self) -> &NodeLayout {
        &self.layout
    }

    /// Every attribute of the `<node>` element as written, in the order the reader keeps them.
    pub fn attributes(&self) -> &[(String, String)] {
        &self.attributes
    }

    /// The child elements of `<node>` the model does not interpret, in document order.
    pub fn ignored(&self) -> &[IgnoredElement] {
        &self.ignored
    }

    /// Starts building a new variable with this id.
    ///
    /// The builder cannot produce an invalid value: every method sets one part of the variable,
    /// and [`build`](VariableBuilder::build) assembles the element with the attributes the
    /// format gives it (`id` and `maxvalue` always, the others when set). A variable built this
    /// way carries the expression terms and the annotation links and comment the builder
    /// received, and no layout and no ignored content; the parameter-based encoding of the
    /// update function, the layout and the ignored content come from reading a document that
    /// has them.
    pub fn builder(id: impl Into<String>) -> VariableBuilder {
        VariableBuilder {
            id: id.into(),
            name: None,
            max_level: 1,
            base_value: None,
            is_input: false,
            terms: Vec::new(),
            annotations: Annotations::default(),
        }
    }
}

/// Builds a [`Variable`], one part at a time; see [`Variable::builder`].
#[derive(Debug, Clone)]
pub struct VariableBuilder {
    id: String,
    name: Option<String>,
    max_level: u32,
    base_value: Option<u32>,
    is_input: bool,
    terms: Vec<ExpressionTerm>,
    annotations: Annotations,
}

impl VariableBuilder {
    /// Sets the display name (`name` attribute) of the variable.
    pub fn with_name(mut self, name: impl Into<String>) -> Self {
        self.name = Some(name.into());
        self
    }

    /// Sets the highest level (`maxvalue` attribute) of the variable; the default is 1.
    pub fn with_max_level(mut self, level: u32) -> Self {
        self.max_level = level;
        self
    }

    /// Sets the `basevalue` attribute of the variable.
    pub fn with_base_value(mut self, value: u32) -> Self {
        self.base_value = Some(value);
        self
    }

    /// Marks the variable as an input (`input="true"`).
    pub fn as_input(self) -> Self {
        self.with_input(true)
    }

    /// Adds one `<value>` element: the level the expressions select, and the expressions
    /// themselves — the expression-based encoding of the update function. Several calls add
    /// several terms, in call order; the reader keeps the document order of the `<value>`
    /// elements, which is the order this builds.
    ///
    /// `conditions` may not be empty (see [`ExpressionTerm::new`]); the text of an expression is
    /// written as given and read back unchanged, but the crate's semantics functions parse it
    /// when the model is given meaning.
    pub fn with_expression_term(
        mut self,
        level: u32,
        conditions: impl IntoIterator<Item = impl Into<String>>,
    ) -> Self {
        self.terms.push(ExpressionTerm::new(
            level,
            conditions.into_iter().map(Into::into).collect(),
        ));
        self
    }

    /// Adds one annotation link: a `xlink:href` of a `<link>` element of the variable's
    /// annotation. Several calls add several links, in call order.
    pub fn with_annotation_link(mut self, href: impl Into<String>) -> Self {
        self.annotations.links.push(href.into());
        self
    }

    /// Sets the comment of the variable's annotation: the text of its `<comment>` element. A
    /// second call replaces the first.
    pub fn with_annotation_comment(mut self, comment: impl Into<String>) -> Self {
        self.annotations.comment = Some(comment.into());
        self
    }

    fn with_input(mut self, is_input: bool) -> Self {
        self.is_input = is_input;
        self
    }

    /// Assembles the variable. It carries no layout and no ignored content, and its attributes
    /// are the ones the format gives it, in the order the reader produces.
    pub fn build(self) -> Variable {
        let mut attributes: Vec<(String, String)> = vec![
            ("id".to_string(), self.id.clone()),
            ("maxvalue".to_string(), self.max_level.to_string()),
        ];
        if let Some(name) = &self.name {
            attributes.push(("name".to_string(), name.clone()));
        }
        if let Some(base_value) = self.base_value {
            attributes.push(("basevalue".to_string(), base_value.to_string()));
        }
        if self.is_input {
            attributes.push(("input".to_string(), "true".to_string()));
        }
        attributes.sort_by(|(a, _), (b, _)| a.cmp(b));
        Variable {
            id: self.id,
            name: self.name,
            max_level: self.max_level,
            base_value: self.base_value,
            is_input: self.is_input,
            parameters: Vec::new(),
            terms: self.terms,
            annotations: self.annotations,
            layout: NodeLayout {
                kind: NodeLayoutKind::Empty,
                attributes: Vec::new(),
            },
            attributes,
            ignored: Vec::new(),
        }
    }
}

/// One `<parameter>` element of a node: the parameter-based encoding of an update function.
///
/// `active_interactions` is the `idActiveInteractions` attribute — the space-separated list of
/// incoming edge references whose presence selects the level — and `value` is the `val` attribute
/// (the level the entry selects; the format default is 0). An entry without
/// `idActiveInteractions` selects its level on its own.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ParameterEntry {
    pub(crate) active_interactions: Option<String>,
    pub(crate) value: u32,
}

impl ParameterEntry {
    /// An entry that selects `value` when every edge of `active_interactions` is present: the
    /// references are the space-separated `idActiveInteractions` text, exactly as the format
    /// writes it, and [`None`] is the entry that carries no such attribute (it selects its level
    /// on its own).
    pub fn new(value: u32, active_interactions: Option<&str>) -> Self {
        Self {
            active_interactions: active_interactions.map(str::to_string),
            value,
        }
    }

    /// The incoming edge references whose presence selects the level, exactly as written
    /// (space-separated), or [`None`] when the element carries no `idActiveInteractions`.
    pub fn active_interactions(&self) -> Option<&str> {
        self.active_interactions.as_deref()
    }

    /// The level the entry selects (`val` attribute; the format default is 0).
    pub fn value(&self) -> u32 {
        self.value
    }
}

/// One `<value>` element of a node: the expression-based encoding of one level of the update
/// function.
///
/// `level` is the `val` attribute of the element (the level the expressions select), and
/// `conditions` are the `str` attributes of its `<exp>` children, in document order — the format
/// allows more than one expression per level, and keeps them all. The text of an expression is
/// kept as written; reading its structure is the business of whoever gives the model semantics.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ExpressionTerm {
    pub(crate) level: u32,
    pub(crate) conditions: Vec<String>,
}

impl ExpressionTerm {
    /// A term that selects `level` when any of `conditions` holds: `conditions` are the `str`
    /// attributes of the element's `<exp>` children, in the order the format keeps them.
    ///
    /// The list may not be empty: a `<value>` element without an expression reads back without
    /// the term (the format's reader keeps no such element), so a term the model should survive
    /// writing holds at least one expression. The text of an expression is kept as written;
    /// reading its structure is the business of whoever gives the model semantics.
    pub fn new(level: u32, conditions: Vec<String>) -> Self {
        Self { level, conditions }
    }

    /// The level the term selects (`val` attribute; the format default is 0).
    pub fn level(&self) -> u32 {
        self.level
    }

    /// The expressions of the term, in document order, exactly as written.
    pub fn conditions(&self) -> &[String] {
        &self.conditions
    }
}

/// An `<edge>` element: one regulation of the model.
///
/// `source` and `target` are the `from` and `to` attributes (the ids of the variables the
/// regulation goes between); `min_value` and `max_value` are the `minvalue` and `maxvalue`
/// attributes — the levels of the source at which the regulation acts (the format default for
/// `minvalue` is 1, and `maxvalue` is unbounded when absent); `sign` is the `sign` attribute;
/// `effects` are the per-level signs of the `effects` attribute, the shape GINsim 3 writes for
/// regulations whose sign depends on the level of the source. A level written after a colon in
/// an expression (`A:1`) names an edge of this shape: its identity is the data the model keeps,
/// because the edge, not a threshold, is what the expression refers to.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Edge {
    pub(crate) id: Option<String>,
    pub(crate) source: String,
    pub(crate) target: String,
    pub(crate) min_value: Option<u32>,
    pub(crate) max_value: Option<u32>,
    pub(crate) sign: Option<Sign>,
    pub(crate) effects: Vec<EdgeEffect>,
    pub(crate) annotations: Annotations,
    pub(crate) layout: EdgeLayout,
    pub(crate) attributes: Vec<(String, String)>,
    pub(crate) ignored: Vec<IgnoredElement>,
}

impl Edge {
    /// The `id` of the edge, when it carries one (the format allows an edge without one).
    pub fn id(&self) -> Option<&str> {
        self.id.as_deref()
    }

    /// The id of the variable the regulation goes from.
    pub fn source(&self) -> &str {
        &self.source
    }

    /// The id of the variable the regulation goes to.
    pub fn target(&self) -> &str {
        &self.target
    }

    /// The `minvalue` attribute: the lowest level of the source at which the regulation acts.
    pub fn min_value(&self) -> Option<u32> {
        self.min_value
    }

    /// The `maxvalue` attribute: the highest level of the source at which the regulation acts,
    /// when it carries one (unbounded otherwise).
    pub fn max_value(&self) -> Option<u32> {
        self.max_value
    }

    /// The `sign` attribute, when the element carries one.
    pub fn sign(&self) -> Option<Sign> {
        self.sign
    }

    /// The per-level signs of the `effects` attribute, in the order the attribute wrote them.
    pub fn effects(&self) -> &[EdgeEffect] {
        &self.effects
    }

    /// The annotations of the edge.
    pub fn annotations(&self) -> &Annotations {
        &self.annotations
    }

    /// The layout of the edge: its line, in either of the two representations the format uses.
    pub fn layout(&self) -> &EdgeLayout {
        &self.layout
    }

    /// Every attribute of the `<edge>` element as written, in the order the reader keeps them.
    pub fn attributes(&self) -> &[(String, String)] {
        &self.attributes
    }

    /// The child elements of `<edge>` the model does not interpret, in document order.
    pub fn ignored(&self) -> &[IgnoredElement] {
        &self.ignored
    }

    /// Starts building a new edge from `source` to `target`: the two ids the format requires.
    ///
    /// The builder cannot produce an invalid value: [`build`](EdgeBuilder::build) assembles the
    /// element with the attributes the format gives it, in the order the reader produces. An
    /// edge built this way carries no annotations, no layout and no ignored content, and its
    /// `effects` attribute is empty; those come from reading a document that has them. Adding it
    /// to a model is [`GinsimModel::add_edge`](crate::GinsimModel::add_edge), which checks the
    /// endpoints against the graph.
    pub fn builder(source: impl Into<String>, target: impl Into<String>) -> EdgeBuilder {
        EdgeBuilder {
            id: None,
            source: source.into(),
            target: target.into(),
            min_value: None,
            max_value: None,
            sign: None,
        }
    }
}

/// Builds an [`Edge`], one part at a time; see [`Edge::builder`].
#[derive(Debug, Clone)]
pub struct EdgeBuilder {
    id: Option<String>,
    source: String,
    target: String,
    min_value: Option<u32>,
    max_value: Option<u32>,
    sign: Option<Sign>,
}

impl EdgeBuilder {
    /// Sets the `id` of the edge. The format allows an edge without one; the references of a
    /// parameter table that name edges by id find only the ones that carry one.
    pub fn with_id(mut self, id: impl Into<String>) -> Self {
        self.id = Some(id.into());
        self
    }

    /// Sets the `minvalue` attribute: the lowest level of the source at which the edge acts.
    /// Without it the format default (1) applies, and a reference `X:k` in an expression does
    /// not name this edge — only an *explicit* `minvalue` does.
    pub fn with_min_value(mut self, level: u32) -> Self {
        self.min_value = Some(level);
        self
    }

    /// Sets the `maxvalue` attribute: the highest level of the source at which the edge acts;
    /// without it the edge acts at every level above `minvalue`.
    pub fn with_max_value(mut self, level: u32) -> Self {
        self.max_value = Some(level);
        self
    }

    /// Sets the `sign` attribute of the edge.
    pub fn with_sign(mut self, sign: Sign) -> Self {
        self.sign = Some(sign);
        self
    }

    /// Assembles the edge. Its attributes are the ones set, in the order the reader produces
    /// them (sorted by name, which is the order every attribute of a GINsim document has).
    pub fn build(self) -> Edge {
        let mut attributes: Vec<(String, String)> = Vec::new();
        if let Some(id) = &self.id {
            attributes.push(("id".to_string(), id.clone()));
        }
        attributes.push(("from".to_string(), self.source.clone()));
        attributes.push(("to".to_string(), self.target.clone()));
        if let Some(min) = self.min_value {
            attributes.push(("minvalue".to_string(), min.to_string()));
        }
        if let Some(max) = self.max_value {
            attributes.push(("maxvalue".to_string(), max.to_string()));
        }
        if let Some(sign) = self.sign {
            attributes.push(("sign".to_string(), sign.as_str().to_string()));
        }
        attributes.sort_by(|(a, _), (b, _)| a.cmp(b));
        Edge {
            id: self.id,
            source: self.source,
            target: self.target,
            min_value: self.min_value,
            max_value: self.max_value,
            sign: self.sign,
            effects: Vec::new(),
            annotations: Annotations::default(),
            layout: EdgeLayout {
                kind: EdgeLayoutKind::Empty,
                attributes: Vec::new(),
            },
            attributes,
            ignored: Vec::new(),
        }
    }
}

/// One `level:sign` pair of an edge's `effects` attribute.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct EdgeEffect {
    pub(crate) level: u32,
    pub(crate) sign: Sign,
}

impl EdgeEffect {
    /// The level of the source at which the effect holds.
    pub fn level(&self) -> u32 {
        self.level
    }

    /// The sign of the effect at that level.
    pub fn sign(&self) -> Sign {
        self.sign
    }
}

/// The annotations of an element: its links and its comment.
///
/// `links` are the `xlink:href` values of the `<link>` elements of the annotation's link list,
/// in document order; `comment` is the text of the `<comment>` element, as written. The
/// attributes and the ignored children of the `<annotation>` element are kept as well.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default)]
pub struct Annotations {
    pub(crate) links: Vec<String>,
    pub(crate) comment: Option<String>,
    pub(crate) attributes: Vec<(String, String)>,
    pub(crate) ignored: Vec<IgnoredElement>,
}

impl Annotations {
    /// Whether the annotation holds nothing at all.
    pub fn is_empty(&self) -> bool {
        self.links.is_empty()
            && self.comment.is_none()
            && self.attributes.is_empty()
            && self.ignored.is_empty()
    }

    /// The link targets, in document order.
    pub fn links(&self) -> &[String] {
        &self.links
    }

    /// The comment of the annotation, exactly as written.
    pub fn comment(&self) -> Option<&str> {
        self.comment.as_deref()
    }

    /// Every attribute of the `<annotation>` element as written.
    pub fn attributes(&self) -> &[(String, String)] {
        &self.attributes
    }

    /// The child elements of `<annotation>` the model does not interpret.
    pub fn ignored(&self) -> &[IgnoredElement] {
        &self.ignored
    }
}

/// A `<nodestyle>` or `<edgestyle>` element: a named visual definition.
///
/// The attributes vary between the documents (the shape GINsim 2 writes holds background,
/// foreground, text and shape for nodes; the documents of GINsim 3 add width, height and
/// per-level `properties`; edge styles hold color, pattern, line width and per-sign
/// `properties`), so the style keeps every attribute as written and gives typed accessors for
/// the ones the format names.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Style {
    pub(crate) name: Option<String>,
    pub(crate) attributes: Vec<(String, String)>,
}

impl Style {
    /// The `name` of the style, when it carries one.
    pub fn name(&self) -> Option<&str> {
        self.name.as_deref()
    }

    /// Every attribute of the element as written.
    pub fn attributes(&self) -> &[(String, String)] {
        &self.attributes
    }

    /// The `background` attribute, when present.
    pub fn background(&self) -> Option<&str> {
        attr(self.attributes.iter(), "background")
    }

    /// The `foreground` attribute, when present.
    pub fn foreground(&self) -> Option<&str> {
        attr(self.attributes.iter(), "foreground")
    }

    /// The `text` attribute (the colour of the node label), when present.
    pub fn text_color(&self) -> Option<&str> {
        attr(self.attributes.iter(), "text")
    }

    /// The `shape` attribute, when present.
    pub fn shape(&self) -> Option<&str> {
        attr(self.attributes.iter(), "shape")
    }

    /// The `width` attribute, when present.
    pub fn width(&self) -> Option<&str> {
        attr(self.attributes.iter(), "width")
    }

    /// The `height` attribute, when present.
    pub fn height(&self) -> Option<&str> {
        attr(self.attributes.iter(), "height")
    }

    /// The `properties` attribute, when present: the per-level colours of a node style
    /// (`intermediate:#ffff00 active:#ffc800`) or the per-sign colours of an edge style
    /// (`positive:#000000 negative:#c80000 dual:#0000c8`).
    pub fn properties(&self) -> Option<&str> {
        attr(self.attributes.iter(), "properties")
    }

    /// The `color` attribute (an edge style), when present.
    pub fn color(&self) -> Option<&str> {
        attr(self.attributes.iter(), "color")
    }

    /// The `pattern` attribute (an edge style), when present.
    pub fn pattern(&self) -> Option<&str> {
        attr(self.attributes.iter(), "pattern")
    }

    /// The `line_width` attribute (an edge style), when present.
    pub fn line_width(&self) -> Option<&str> {
        attr(self.attributes.iter(), "line_width")
    }
}

/// The layout of a node: where it sits and how it is drawn.
///
/// The format writes layouts in two shapes, and the model keeps whichever the document used:
/// the **attributed** shape of GINsim 3 (`<nodevisualsetting x=".." y=".." style=".."/>`, the
/// position and the style name as attributes) and the **shaped** shape of GINsim 2 (a `<rect>`,
/// `<ellipse>` or `<point>` child carrying the geometry as attributes). The attributes of either
/// shape are kept as written, including the ones the model does not name.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct NodeLayout {
    pub(crate) kind: NodeLayoutKind,
    pub(crate) attributes: Vec<(String, String)>,
}

impl NodeLayout {
    /// The shape of the layout: which of the two representations the document used.
    pub fn kind(&self) -> NodeLayoutKind {
        self.kind
    }

    /// Every attribute of the `<nodevisualsetting>` element (or of its shape child), as written.
    pub fn attributes(&self) -> &[(String, String)] {
        &self.attributes
    }

    /// The `x` attribute, when present.
    pub fn x(&self) -> Option<&str> {
        attr(self.attributes.iter(), "x")
    }

    /// The `y` attribute, when present.
    pub fn y(&self) -> Option<&str> {
        attr(self.attributes.iter(), "y")
    }

    /// The `style` attribute — the name of the node style the layout refers to — when present.
    pub fn style(&self) -> Option<&str> {
        attr(self.attributes.iter(), "style")
    }

    /// The geometry of the shape child, when the layout has one.
    pub fn shape(&self) -> Option<NodeShapeGeometry<'_>> {
        match self.kind {
            NodeLayoutKind::Rect | NodeLayoutKind::Ellipse | NodeLayoutKind::Point => {
                Some(NodeShapeGeometry {
                    attributes: &self.attributes,
                })
            }
            NodeLayoutKind::Empty | NodeLayoutKind::Attributed => None,
        }
    }
}

/// Which of the two layout representations a node uses.
///
/// The set is closed by the two representations the format uses today; it is open so that a
/// later version of the format can add one without breaking a match.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum NodeLayoutKind {
    /// The element is empty: no position, no shape.
    Empty,
    /// The attributed shape of GINsim 3: `x`, `y` and `style` as attributes.
    Attributed,
    /// The shaped shape of GINsim 2: a `<rect>` child.
    Rect,
    /// The shaped shape of GINsim 2: an `<ellipse>` child.
    Ellipse,
    /// The shaped shape of GINsim 2: a `<point>` child.
    Point,
}

/// The geometry of a shaped node layout: the attributes of its `<rect>`, `<ellipse>` or `<point>`
/// child, read by name.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct NodeShapeGeometry<'a> {
    attributes: &'a [(String, String)],
}

impl NodeShapeGeometry<'_> {
    /// The `x` attribute of the shape child, when present.
    pub fn x(&self) -> Option<&str> {
        attr(self.attributes.iter(), "x")
    }

    /// The `y` attribute of the shape child, when present.
    pub fn y(&self) -> Option<&str> {
        attr(self.attributes.iter(), "y")
    }

    /// The `width` attribute of the shape child, when present.
    pub fn width(&self) -> Option<&str> {
        attr(self.attributes.iter(), "width")
    }

    /// The `height` attribute of the shape child, when present.
    pub fn height(&self) -> Option<&str> {
        attr(self.attributes.iter(), "height")
    }

    /// The `backgroundColor` attribute of the shape child, when present.
    pub fn background_color(&self) -> Option<&str> {
        attr(self.attributes.iter(), "backgroundColor")
    }

    /// The `foregroundColor` attribute of the shape child, when present.
    pub fn foreground_color(&self) -> Option<&str> {
        attr(self.attributes.iter(), "foregroundColor")
    }

    /// The `textColor` attribute of the shape child, when present.
    pub fn text_color(&self) -> Option<&str> {
        attr(self.attributes.iter(), "textColor")
    }
}

/// The layout of an edge: how its line is drawn.
///
/// As for nodes, the format writes edge layouts in two shapes: the **attributed** shape of
/// GINsim 3 (`points`, `anchor`, `curve` and `style` as attributes of
/// `<edgevisualsetting>`) and the shaped shape of GINsim 2 (a `<polyline>` child carrying the
/// points and the line style). Both keep their attributes as written.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct EdgeLayout {
    pub(crate) kind: EdgeLayoutKind,
    pub(crate) attributes: Vec<(String, String)>,
}

impl EdgeLayout {
    /// The shape of the layout: which of the two representations the document used.
    pub fn kind(&self) -> EdgeLayoutKind {
        self.kind
    }

    /// Every attribute of the `<edgevisualsetting>` element (or of its `<polyline>` child), as
    /// written.
    pub fn attributes(&self) -> &[(String, String)] {
        &self.attributes
    }

    /// The `points` attribute, when present: the points of the line, space-separated pairs.
    pub fn points(&self) -> Option<&str> {
        attr(self.attributes.iter(), "points")
    }

    /// The `style` attribute — the name of the edge style the layout refers to — when present.
    pub fn style(&self) -> Option<&str> {
        attr(self.attributes.iter(), "style")
    }

    /// The `line_style` attribute of the polyline, when present.
    pub fn line_style(&self) -> Option<&str> {
        attr(self.attributes.iter(), "line_style")
    }

    /// The `line_color` attribute of the polyline, when present.
    pub fn line_color(&self) -> Option<&str> {
        attr(self.attributes.iter(), "line_color")
    }

    /// The `line_width` attribute, when present.
    pub fn line_width(&self) -> Option<&str> {
        attr(self.attributes.iter(), "line_width")
    }
}

/// Which of the two layout representations an edge uses.
///
/// As for nodes: closed by what the format uses today, open so a later version can add one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum EdgeLayoutKind {
    /// The element is empty: no line data.
    Empty,
    /// The attributed shape of GINsim 3: `points`, `anchor`, `curve` and `style` as attributes.
    Attributed,
    /// The shaped shape of GINsim 2: a `<polyline>` child.
    Polyline,
}

/// Reads one attribute by local name from a kept attribute list.
fn attr<'a, I>(mut attributes: I, name: &str) -> Option<&'a str>
where
    I: Iterator<Item = &'a (String, String)>,
{
    attributes
        .find(|(key, _)| {
            key == name || key.rsplit_once(':').is_some_and(|(_, local)| local == name)
        })
        .map(|(_, value)| value.as_str())
}

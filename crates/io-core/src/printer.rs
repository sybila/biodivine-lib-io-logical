use crate::dialect::{Associativity, Dialect, Operator, OperatorKind};
use crate::expression::Expression;

/// Prints `expression` in `dialect`, with the parentheses that make the output parse back to the
/// same expression.
pub(crate) fn print(dialect: &Dialect, expression: &Expression) -> String {
    let mut out = String::new();
    Printer { dialect }.write(&mut out, expression);
    out
}

struct Printer<'a> {
    dialect: &'a Dialect,
}

impl Printer<'_> {
    fn write(&self, out: &mut String, expression: &Expression) {
        match expression {
            Expression::Identifier { name, .. }
                if self.dialect.has_quoted_identifiers()
                    && !self.dialect.is_bare_identifier(name) =>
            {
                out.push('"');
                out.push_str(name);
                out.push('"');
            }
            Expression::Identifier { name: text, .. } | Expression::Literal { text, .. } => {
                out.push_str(text);
            }
            Expression::Call {
                name, arguments, ..
            } => {
                out.push_str(name);
                out.push('(');
                for (index, argument) in arguments.iter().enumerate() {
                    if index > 0 {
                        out.push_str(", ");
                    }
                    self.write(out, argument);
                }
                out.push(')');
            }
            Expression::Prefix { operator, operand } => {
                let start = out.len();
                out.push_str(operator);
                self.write_operand(out, expression, operand, true);
                // The operator can need a space after it: `not a` is not `nota`, and `- -a` is not
                // `--a` when there is an operator `--`. An operator that is a word always has the
                // space, because `not (a)` is easier to read than `not(a)`.
                if self.dialect.identifier().matches(operator)
                    || self.dialect.operator_length_at(&out[start..]) != Some(operator.len())
                {
                    out.insert(start + operator.len(), ' ');
                }
            }
            Expression::Infix { operator, .. } | Expression::Nary { operator, .. } => {
                for (index, operand) in expression.children().enumerate() {
                    if index > 0 {
                        out.push(' ');
                        out.push_str(operator);
                        out.push(' ');
                    }
                    self.write_operand(out, expression, operand, index == 0);
                }
            }
            Expression::Conditional {
                condition,
                on_true,
                on_false,
            } => {
                // The two branches are whole expressions and never need parentheses.
                self.write_operand(out, expression, condition, true);
                out.push_str(" ? ");
                self.write(out, on_true);
                out.push_str(" : ");
                self.write(out, on_false);
            }
        }
    }

    fn write_operand(
        &self,
        out: &mut String,
        parent: &Expression,
        operand: &Expression,
        is_first: bool,
    ) {
        if self.needs_parentheses(parent, operand, is_first) {
            out.push('(');
            self.write(out, operand);
            out.push(')');
        } else {
            self.write(out, operand);
        }
    }

    /// Whether `operand` must be in parentheses as an operand of `parent`.
    ///
    /// An operand that binds tighter than its parent needs none, and one that binds looser does.
    /// With the same precedence, the associativity of the parent decides. An operator that the
    /// dialect does not define gets parentheses everywhere, to show the structure.
    ///
    /// A prefix operator that binds looser than its parent always gets parentheses. The last
    /// operand could do without them (`a & !b`), but only if no other operator follows it.
    fn needs_parentheses(&self, parent: &Expression, operand: &Expression, is_first: bool) -> bool {
        match (parent, operand) {
            (
                _,
                Expression::Identifier { .. }
                | Expression::Literal { .. }
                | Expression::Call { .. },
            ) => return false,
            (_, Expression::Conditional { .. }) => return true,
            (Expression::Conditional { .. }, _) => return false,
            _ => {}
        }
        let (Some(outer), Some(inner)) = (self.operator_of(parent), self.operator_of(operand))
        else {
            return true;
        };
        let (outer_binds, inner_binds) = (outer.precedence(), inner.precedence());
        match (outer.kind(), inner.kind()) {
            // A prefix operator binds tighter than another operator of the same precedence.
            (_, OperatorKind::Prefix) => inner_binds < outer_binds,
            (OperatorKind::Prefix, _) => inner_binds <= outer_binds,
            _ if inner_binds == outer_binds => match outer.associativity() {
                Associativity::Left => !is_first,
                Associativity::Right => is_first,
                Associativity::NonAssociative => true,
            },
            _ => inner_binds < outer_binds,
        }
    }

    /// The operator of the dialect that `expression` applies.
    fn operator_of(&self, expression: &Expression) -> Option<&Operator> {
        match expression {
            Expression::Prefix { operator, .. } => self.dialect.prefix_operator(operator),
            Expression::Infix { operator, .. } | Expression::Nary { operator, .. } => {
                self.dialect.infix_operator(operator)
            }
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Span;

    fn leaf(name: &str) -> Expression {
        Expression::identifier(name, Span::new(0, name.len()))
    }

    #[test]
    fn a_conditional_has_parentheses_only_where_they_are_needed() {
        let dialect = Dialect::builder()
            .with_operator(Operator::nary("&", 1))
            .build()
            .expect("valid");
        let conditional = |names: [&str; 3]| {
            let [condition, on_true, on_false] = names.map(leaf);
            Expression::conditional(condition, on_true, on_false)
        };
        let cases = [
            (conditional(["c", "a", "b"]), "c ? a : b"),
            (
                Expression::conditional(
                    leaf("c"),
                    conditional(["d", "e", "f"]),
                    conditional(["g", "h", "i"]),
                ),
                "c ? d ? e : f : g ? h : i",
            ),
            (
                Expression::nary("&", [conditional(["c", "a", "b"]), leaf("d")]).unwrap(),
                "(c ? a : b) & d",
            ),
            (
                Expression::conditional(conditional(["c", "a", "b"]), leaf("d"), leaf("e")),
                "(c ? a : b) ? d : e",
            ),
            (
                Expression::conditional(
                    Expression::nary("&", [leaf("a"), leaf("b")]).unwrap(),
                    leaf("d"),
                    leaf("e"),
                ),
                "a & b ? d : e",
            ),
        ];
        for (expression, expected) in cases {
            assert_eq!(dialect.print_expression(&expression), expected);
        }
    }

    #[test]
    fn a_name_has_quotes_only_where_they_are_needed() {
        let dialect = Dialect::builder()
            .with_operator(Operator::nary("&", 1))
            .with_operator(Operator::prefix("not", 2))
            .with_constants(["true"])
            .with_quoted_identifiers()
            .build()
            .expect("valid");
        let cases = [
            (r#""a" & a"#, "a & a"),
            (r#"not "a (b), c" & "β""#, r#"not "a (b), c" & "β""#),
            (r#""not" & "notch""#, r#""not" & notch"#),
            (r#"true & "true""#, r#"true & "true""#),
            ("\" a\n\" & \"1\"", "\" a\n\" & \"1\""),
        ];
        for (text, expected) in cases {
            let parsed = crate::parse_expression(&dialect, text)
                .expect(text)
                .into_value();
            let printed = dialect.print_expression(&parsed);
            assert_eq!(printed, expected);
            let again = crate::parse_expression(&dialect, &printed).expect("valid");
            assert_eq!(again.value(), &parsed);
        }
    }

    #[test]
    fn an_unknown_operator_gets_parentheses() {
        let dialect = Dialect::builder()
            .with_operator(Operator::nary("&", 1))
            .build()
            .expect("valid");
        let unknown = Expression::infix(leaf("a"), "?!", leaf("b"));
        let and = Expression::nary("&", [unknown, leaf("c")]).unwrap();
        assert_eq!(dialect.print_expression(&and), "(a ?! b) & c");
    }
}

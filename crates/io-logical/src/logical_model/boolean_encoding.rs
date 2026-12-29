mod conditions;
mod names;
mod regulations;

use conditions::Encoder;
use names::Names;

use crate::{Condition, Level, LogicalModel, UpdateFunction, Variable, VariableName};
impl LogicalModel {
    /// Creates a Boolean model that behaves similarly to this one.
    ///
    /// Each variable `x` with a maximum level `m` above 1 is replaced by the Boolean variables
    /// `x_b1`, ..., `x_bm`. The level of `x` is the highest `k` for which `x_b1`, ..., `x_bk` are
    /// active:
    ///
    /// | `x_b1` | `x_b2` | `x_b3` | level of `x` |
    /// | --- | --- | --- | --- |
    /// | 0 | 0 | 0 | 0 |
    /// | 1 | 0 | 0 | 1 |
    /// | 1 | 1 | 0 | 2 |
    /// | 1 | 1 | 1 | 3 |
    ///
    /// This is the encoding of Van Ham, as described by Didier, Remy and Chaouiya in [Mapping
    /// multivalued onto Boolean dynamics](https://hal.science/hal-00656334) (2011).
    ///
    /// The variable `x_bk` is updated to `x_b1 & ... & x_b(k-1) & (f | (x_bk & x_b(k+1)))`, where `f`
    /// is the condition under which the update function of `x` selects at least the level `k`. The
    /// update functions of all variables are changed to use the new variables.
    ///
    /// The states in which a lower variable is not active, but a higher one is, do not represent a
    /// level. The original encoding does not define what happens in them. The functions above are the
    /// same as in the library [bioLQM](https://github.com/colomoto/bioLQM), and such states do not
    /// change the long-term behavior:
    ///
    /// - They are never reached from the other states.
    /// - They are left after one step with synchronous updates. With asynchronous updates, a state
    ///   that represents a level can always be reached. No attractor contains them.
    ///
    /// **A variable changes by one level in each step** in the new model, even when its update function
    /// selects a more distant level.
    ///
    /// # Unknown functions
    ///
    /// Variables without an update function get a new uninterpreted function first, as in
    /// [`LogicalModel::turn_unknown_functions_into_symbols`]. So every variable of the new model has
    /// an update function.
    ///
    /// Functions with more than two levels are replaced in the same way as variables. For example,
    /// `f(x) >= 2` is `f_b1(...) & f_b2(...)`, where the arguments are the conditions `x >= 1`,
    /// `x >= 2`, and so on. Every possible function has such a form, but some have several of them,
    /// because the value of `f_b2` does not matter when `f_b1` is not active. A call in an argument of
    /// another one is repeated for each level, so the result can be large when many calls are nested.
    ///
    /// # Regulations
    ///
    /// A regulation is replaced by regulations between the new variables, which require the same as
    /// the original one where this is possible:
    ///
    /// - A positive or negative sign stays the same. A dual one becomes unrestricted, because it is
    ///   not known which variables have which effect.
    /// - An inessential regulation stays inessential. When an essential one has a Boolean target, the
    ///   variable for the first level of the source is essential. Otherwise, only some of the new
    ///   variables have to be essential, and it is not known which ones.
    /// - A threshold is replaced by regulations of the variables for this level and all lower ones.
    /// - The variables for the levels of the same original variable also regulate each other. This is
    ///   a positive effect, so a negative regulation of a variable by itself becomes unrestricted.
    ///
    /// Regulations between Boolean variables are not changed.
    ///
    /// # Other data
    ///
    /// The name and annotations of the model and the initial levels are kept. The display names and
    /// annotations of the variables, regulations and functions that are replaced by new ones are not
    /// included. When a name such as `x_b1` is already used, a number is added to it (`x_b1_2`).
    ///
    /// # Example
    ///
    /// ```
    /// use biodivine_lib_io_logical::{LogicalModel, Variable, variable_name};
    ///
    /// let mut variable = Variable::new(variable_name!("x"));
    /// variable.set_max_level(2).expect("valid");
    /// let mut model = LogicalModel::new();
    /// model.add_variable(variable).expect("a new name");
    ///
    /// let encoded = model.boolean_encoding();
    /// let names: Vec<&str> = encoded.variables().iter().map(|it| it.name().as_str()).collect();
    /// assert_eq!(names, ["x_b1", "x_b2"]);
    /// ```
    pub fn boolean_encoding(&self) -> LogicalModel {
        let mut model = self.clone();
        model.turn_unknown_functions_into_symbols();
        model.encode()
    }

    fn encode(&self) -> LogicalModel {
        let names = Names::new(self);
        let encoder = Encoder::new(self, &names);
        let mut result = LogicalModel::new();
        result.set_name(self.name().map(str::to_owned));
        *result.annotations_mut() = self.annotations().clone();
        for function in self.functions() {
            result.functions.extend(encoder.encode_symbol(function));
        }
        for variable in self.variables() {
            if let Some(bits) = names.variables.get(variable.name()) {
                let encoded = encode_variable(variable, bits, &encoder);
                result.variables.extend(encoded);
            } else {
                let mut variable = variable.clone();
                variable.map_conditions(|it| encoder.encode_condition(it));
                result.variables.push(variable);
            }
        }
        result.regulations = regulations::encode_regulations(self, &names);
        result
    }
}

/// Creates the Boolean variables for one variable, which must have an update function.
fn encode_variable(
    variable: &Variable,
    bits: &[VariableName],
    encoder: &Encoder<'_>,
) -> Vec<Variable> {
    let function = variable.update_function();
    let function = function.expect("missing functions were replaced");
    // The general form is also correct for an input, but this one is shorter.
    let is_input = *function == variable.identity();
    let is_active = |name: &VariableName| Condition::at_least(name, Level::ONE);
    let encode_level = |(index, level): (usize, Level)| {
        let mut encoded = Variable::new(bits[index].clone());
        let initial = variable
            .initial_level()
            .map(|initial| match initial >= level {
                true => Level::ONE,
                false => Level::ZERO,
            });
        let mut condition = if is_input {
            is_active(&bits[index])
        } else {
            encoder.encode_condition(&function.selects_at_least(level))
        };
        // The variable stays active while the next one is active.
        if let Some(next) = bits.get(index + 1)
            && !is_input
        {
            let keep = Condition::and([is_active(&bits[index]), is_active(next)]);
            condition = Condition::or([condition, keep]);
        }
        let lower = bits[..index].iter().map(is_active);
        let function = UpdateFunction::boolean(Condition::and(lower.chain([condition])));
        encoded
            .set_initial_level(initial)
            .and_then(|()| encoded.set_update_function(Some(function)))
            .expect("the variable is Boolean");
        encoded
    };
    let levels = variable.max_level().up_from_one();
    levels.enumerate().map(encode_level).collect()
}

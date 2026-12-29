//! Validation lets other Python threads run, and a signal stops it.
//!
//! Signal handlers only run on the thread that started the interpreter, so this file must contain a
//! single test.

mod common;

#[test]
fn a_signal_stops_long_operations() {
    common::run(
        r##"
import _thread, signal, threading

signal.signal(signal.SIGINT, signal.default_int_handler)

# Many terms that are hard to compare.
C, Op = io.Condition, io.ComparisonOperator
names = [f"v{index}" for index in range(12)]
model = io.LogicalModel()
for name in names:
    model.add_variable(io.Variable(name))
def parity(offset):
    result = C.false_condition()
    for index, name in enumerate(names):
        bit = C.comparison(name, Op.Equal, (index + offset) % 2)
        result = C.or_condition([C.and_condition([result, C.not_condition(bit)]),
            C.and_condition([C.not_condition(result), bit])]) if index < 9 else \
            C.and_condition([result, C.or_condition([bit, result])])
    return result
terms = [io.Term(offset % 2, C.and_condition([parity(offset), parity(offset + 1)]))
    for offset in range(60)]
model.set_update_function("v0", io.UpdateFunction(terms, 0))

for operation in (model.validate, model.make_terms_disjoint):
    # The timer can only send the signal if the operation releases the global interpreter lock.
    timer = threading.Timer(0.05, _thread.interrupt_main)
    timer.start()
    try:
        operation()
    except KeyboardInterrupt as error:
        # Without cancellation, Python raises its own `KeyboardInterrupt` after the operation.
        assert "CancelPython" in str(error), repr(error)
    else:
        raise AssertionError("the signal did not stop the operation")
    timer.join()
"##,
    );
}

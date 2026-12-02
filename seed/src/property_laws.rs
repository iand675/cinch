//! Automatic law sampling runs the ordinary native choice-stream engine.
//! The checker supplies checked generators and a typed predicate closure; this
//! module never fabricates values or substitutes a Rust generator/shrinker.

use crate::core::Value;

/// The result is the native `Result (PropFailure product) Nat`, preserving its
/// original/shrunk witnesses, replay choices and shrink count for diagnostics.
/// `predicate` receives `(a, (b, (..., Unit)))` in generator order.
pub(crate) fn check_generated_law(
    generators: &[Value],
    predicate: Value,
    mut evaluate: impl FnMut(&str, Vec<Value>) -> Result<Value, String>,
) -> Result<Value, String> {
    let mut product = evaluate("Effect.Test.Property.gen-pure", vec![Value::Unit])?;
    for generator in generators.iter().rev() {
        product = evaluate("Effect.Test.Property.gen-pair", vec![generator.clone(), product])?;
    }
    evaluate("Effect.Test.Property.prop-check", vec![product, predicate])
}

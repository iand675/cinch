# Solver relay checkpoint

This lane is parked, not approved for integration. Code tip: `881c2ee2`, child of `af801c46`. The shared plan and status of the other lanes live in `HANDOFF.md` on `lane/integrate`.

The latest change accounts for returned closures and opaque deferred writes. Three focused cases passed: closure age, region decision capture across writes, and a type-variable argument used after a write. Do not infer a clean safety review or full suite from those controls.

Before merging, preserve the actual visible argument position through erased arguments, dictionary prefixes, partial applications and local or projected heads. Track formal origins through aliases, patterns, fields, captures and every forwarding edge. Record proof uses before erasure by identity, not by source spelling. Recheck callbacks, late argument writes, indirect returned closures, memo demand, handlers and deferred region writes. Keep fresh and dropped-evidence controls alongside stale-use refusals.

Run `refinement_call_arguments` alone from `seed/` with `CARGO_INCREMENTAL=0 CARGO_PROFILE_DEV_DEBUG=0 RUST_TEST_THREADS=1` and the base and target overrides unset. The local probe inventory is `/tmp/relay-review/r4/RESULTS.md` if still present. Require an independent review and rerun on the merged tree before landing.

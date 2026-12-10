//! Explicit refinement introduction retains checked erased evidence and payload identity.
mod common;
fn quote(text: &str) -> String {
    let mut out = String::from("\"");
    for ch in text.chars() {
        match ch { '"' => out.push_str("\\\""), '\\' => out.push_str("\\\\"), c if c <= '\u{1f}' => out.push_str(&format!("\\u{:04x}", c as u32)), c => out.push(c) }
    }
    out.push('"'); out
}
#[test]
fn compiled_cinch_uses_actual_guarded_bodies_for_dependent_bounds() {
    let dir = common::project("guarded_call_consumer", &[
        ("cinch/ast.cinch", include_str!("../../compiler/cinch/ast.cinch")),
        ("cinch/report.cinch", include_str!("../../compiler/cinch/report.cinch")),
        ("cinch/check.cinch", include_str!("../../compiler/cinch/check.cinch")),
        ("cinch/resolve.cinch", include_str!("../../compiler/cinch/resolve.cinch")),
        ("cinch/builtin.cinch", include_str!("../../compiler/cinch/builtin.cinch")),
        ("cinch/contracts.cinch", include_str!("../../compiler/cinch/contracts.cinch")),
        ("cinch/load.cinch", include_str!("../../compiler/cinch/load.cinch")),
        ("cinch/interface.cinch", include_str!("../../compiler/cinch/interface.cinch")),
        ("cinch/inputs.cinch", include_str!("../../compiler/cinch/inputs.cinch")),
        ("Main.cinch", include_str!("../../compiler/programs/Run.GuardedCalls.cinch")),
    ]);

    let (_, interfaces) = cinch::driver::check_sources_ifaces("main: Int\nmain = 0\n", "guarded-call-base.cinch").unwrap();
    let mut rows = Vec::new();
    let folder = dir.join("interfaces"); std::fs::create_dir_all(&folder).unwrap();
    for iface in interfaces.iter().filter(|i| i.module != "Main") {
        let path = folder.join(format!("{}.cinchif", iface.module));
        std::fs::write(&path, iface.to_json()).unwrap();
        rows.push(format!("[{},{},{}]", quote(&iface.module), quote(&iface.iface_hash()), quote(&path.display().to_string())));
    }
    rows.sort();
    std::fs::write(dir.join("interfaces.json"), format!("{{\"schema\":1,\"interfaces\":[{}]}}", rows.join(","))).unwrap();
    let cases = vec![
        ("observed byte size retains allocation proof", "import data/bytes\n  write: InRange 0 255 Nat -> InRange 0 255 Nat -> Bytes -> Unit\n  write magic version payload = let n = bytes-len payload in if n >= 256 then () else let bytes = bytes-new (n + 4) in bytes-set bytes 2 n".to_string(), true),
        ("observed byte size keeps proof after preceding writes", "import data/bytes\n  write: InRange 0 255 Nat -> InRange 0 255 Nat -> Bytes -> Unit\n  write magic version payload = let n = bytes-len payload in if n >= 256 then () else let bytes = bytes-new (n + 4) in let a = bytes-set bytes 0 magic in let b = bytes-set bytes 1 version in bytes-set bytes 2 n".to_string(), true),
        ("observed byte size cannot justify the end index", "import data/bytes\n  write: Bytes -> Unit\n  write payload = let n = bytes-len payload in if n >= 256 then () else let bytes = bytes-new n in bytes-set bytes n 0".to_string(), false),
        ("observed byte size cannot justify another buffer", "import data/bytes\n  write: Bytes -> Unit\n  write payload = let n = bytes-len payload in if n >= 256 then () else let bytes = bytes-new (n + 4) in let other = bytes-new 0 in bytes-set other 2 n".to_string(), false),
        ("observed byte size cannot use the wrong range branch", "import data/bytes\n  write: Bytes -> Unit\n  write payload = let n = bytes-len payload in if n >= 256 then let bytes = bytes-new (n + 4) in bytes-set bytes 2 n else ()".to_string(), false),
        ("observed byte size cannot invent allocation slack", "import data/bytes\n  write: Bytes -> Unit\n  write payload = let n = bytes-len payload in if n >= 256 then () else let bytes = bytes-new n in bytes-set bytes 2 n".to_string(), false),
        ("computed-natural-conversion", "import data/nat\n  computed: Nat -> Nat -> Nat -> Nat\n  computed x y z = x + y + z\n  value: Int\n  value = nat-to-int (computed 40 50 60)".to_string(), true),
        ("opaque-dependent-argument", "keep: (n: Nat) -> { out: Nat | out == n }\n  keep n = n\n  value: (Nat -> Nat) -> Nat -> Nat\n  value compute n = keep (compute n)".to_string(), true),
        ("opaque-argument-has-no-positive-equation", "keep: (n > 0) => (n: Nat) -> Nat\n  keep n = n\n  bad: (Nat -> Nat) -> Nat -> Nat\n  bad compute n = keep (compute n)".to_string(), false),
        ("pure-refined-result", "import data/bytes\n  accept-end: (j <= bytes-len b) => (b: Bytes) -> (j: Nat) -> Bytes\n  accept-end b j = b\n  end: (b: Bytes) -> { p: Nat | p <= bytes-len b }\n  end b = bytes-len b\n  slice: Bytes -> Bytes\n  slice b = accept-end b (end b)".to_string(), true),
        ("guarded-refined-result", "import data/bytes\n  accept-end: (j <= bytes-len b) => (b: Bytes) -> (j: Nat) -> Bytes\n  accept-end b j = b\n  end: (i <= bytes-len b) => (b: Bytes) -> (i: Nat) -> { p: Nat | p <= bytes-len b }\n  end b i = i\n  slice: Bytes -> Nat -> Bytes\n  slice b i = if i <= bytes-len b then accept-end b (end b i) else b".to_string(), true),
        ("missing-original-guard", "import data/bytes\n  accept-end: (j <= bytes-len b) => (b: Bytes) -> (j: Nat) -> Bytes\n  accept-end b j = b\n  end: (i <= bytes-len b) => (b: Bytes) -> (i: Nat) -> { p: Nat | p <= bytes-len b }\n  end b i = i\n  slice: Bytes -> Nat -> Bytes\n  slice b i = accept-end b (end b i)".to_string(), false),
        ("wrong-result-contract", "import data/bytes\n  accept-end: (j <= bytes-len b) => (b: Bytes) -> (j: Nat) -> Bytes\n  accept-end b j = b\n  end: (b: Bytes) -> { p: Nat | p <= bytes-len b }\n  end b = bytes-len b + 1\n  slice: Bytes -> Bytes\n  slice b = accept-end b (end b)".to_string(), false),
        ("effectful-refined-result", "import data/bytes\n  accept-end: (j <= bytes-len b) => (b: Bytes) -> (j: Nat) -> Bytes\n  accept-end b j = b\n  slice: forall r. ((source: Bytes) -> [IO r] { p: Nat | p <= bytes-len source }) -> (b: Bytes) -> [IO r] Bytes\n  slice provider b = accept-end b (provider b)".to_string(), true),
        ("cannot-erase-effects", "import data/bytes\n  accept-end: (j <= bytes-len b) => (b: Bytes) -> (j: Nat) -> Bytes\n  accept-end b j = b\n  slice: forall r. ((source: Bytes) -> [IO r] { p: Nat | p <= bytes-len source }) -> (b: Bytes) -> Unit -> Bytes\n  slice provider b u = accept-end b (provider b u)".to_string(), false),
        ("bound-effectful-reference", "import data/bytes\n  accept-end: (j <= bytes-len b) => (b: Bytes) -> (j: Nat) -> Bytes\n  accept-end b j = b\n  slice: forall r. ((source: Bytes) -> [IO r] { p: Nat | p <= bytes-len source }) -> (b: Bytes) -> [IO r] Bytes\n  slice provider b = let value = provider b in accept-end b value".to_string(), true),
        ("bound-effect-erasure", "import data/bytes\n  accept-end: (j <= bytes-len b) => (b: Bytes) -> (j: Nat) -> Bytes\n  accept-end b j = b\n  slice: forall r. ((source: Bytes) -> [IO r] { p: Nat | p <= bytes-len source }) -> (b: Bytes) -> Unit -> Bytes\n  slice provider b u = let value = provider b u in accept-end b value".to_string(), false),
        ("refined-buffer-result", "import data/bytes\n  make: (size: Nat) -> { out: Bytes | size <= bytes-len out }\n  make size = bytes-new size\n  read: Nat -> Nat\n  read n = bytes-get (make (n + 1)) n".to_string(), true),
        ("refined-buffer-too-short", "import data/bytes\n  make: (size: Nat) -> { out: Bytes | size <= bytes-len out }\n  make size = bytes-new size\n  read: Nat -> Nat\n  read n = bytes-get (make (n)) n".to_string(), false),
        ("separate-refined-effects", "require-same: (x == y) => (x: Nat) -> (y: Nat) -> Nat\n  require-same x y = x\n  use: forall r. ( [IO r] { p: Nat | p <= 1 }) -> [IO r] Nat\n  use next = require-same (next) (next)".to_string(), false),
        ("same-bound-refined-effect", "require-same: (x == y) => (x: Nat) -> (y: Nat) -> Nat\n  require-same x y = x\n  use: forall r. ( [IO r] { p: Nat | p <= 1 }) -> [IO r] Nat\n  use next = let value = next in require-same value value".to_string(), true),
        ("character buffer keeps hypothesis-only width bounds", "import data/char\n  import data/string\n  chars-bytes-from: (pos: Nat) -> List Char -> { out: Bytes | pos <= bytes-len out }\n  chars-bytes-from pos cs = case cs of\n    Nil -> bytes-new pos\n    Cons c rest ->\n      let cp = char-code c in\n      let out = chars-bytes-from (pos + utf8-encode-width cp) rest in\n      let u = utf8-encode-into out pos cp in\n      out".to_string(), true),
        ("character buffer cannot invent width space", "import data/char\n  import data/string\n  chars-bytes-from: (pos: Nat) -> List Char -> { out: Bytes | pos <= bytes-len out }\n  chars-bytes-from pos cs = case cs of\n    Nil -> bytes-new pos\n    Cons c rest ->\n      let cp = char-code c in\n      let out = chars-bytes-from pos rest in\n      let u = utf8-encode-into out pos cp in\n      out".to_string(), false),
        ("byte offset result equation", "offset: (extra + bytes-len x <= bytes-len out) => (extra: Nat) -> (x: Bytes) -> (out: Bytes) -> { r: Nat | r + extra + bytes-len x == bytes-len out }\n  offset extra x out = bytes-len out - (extra + bytes-len x)".to_string(), true),
        ("wrong byte offset result equation", "offset: (extra + bytes-len x <= bytes-len out) => (extra: Nat) -> (x: Bytes) -> (out: Bytes) -> { r: Nat | r + extra + bytes-len x == bytes-len out + 1 }\n  offset extra x out = bytes-len out - (extra + bytes-len x)".to_string(), false),
        ("raw byte copy inline", "copy: (extra + bytes-len x <= bytes-len out) => (extra: Nat) -> (x: Bytes) -> (out: Bytes) -> Unit\n  copy extra x out = copy-bytes-into out x (bytes-len out - (extra + bytes-len x)) 0 (bytes-len x)".to_string(), true),
        ("raw byte copy strict offset", "copy: (extra + bytes-len x <= bytes-len out) => (extra: Nat) -> (x: Bytes) -> (out: Bytes) -> Unit\n  copy extra x out = let offset = bytes-len out - (extra + bytes-len x) in copy-bytes-into out x offset 0 (bytes-len x)".to_string(), true),
        ("refined byte copy inline", "copy: (extra: Nat) -> (x: Bytes) -> { out: Bytes | extra + bytes-len x <= bytes-len out } -> Unit\n  copy extra x out = copy-bytes-into out x (bytes-len out - (extra + bytes-len x)) 0 (bytes-len x)".to_string(), true),
        ("refined byte copy strict offset", "copy: (extra: Nat) -> (x: Bytes) -> { out: Bytes | extra + bytes-len x <= bytes-len out } -> Unit\n  copy extra x out = let offset = bytes-len out - (extra + bytes-len x) in copy-bytes-into out x offset 0 (bytes-len x)".to_string(), true),
        ("byte copy missing guard", "bad: (extra: Nat) -> (x: Bytes) -> (out: Bytes) -> Unit\n  bad extra x out = copy-bytes-into out x (bytes-len out - (extra + bytes-len x)) 0 (bytes-len x)".to_string(), false),
        ("byte copy wrong offset", "copy: (extra + bytes-len x <= bytes-len out) => (extra: Nat) -> (x: Bytes) -> (out: Bytes) -> Unit\n  copy extra x out = let offset = bytes-len out - (extra + bytes-len x) + 1 in copy-bytes-into out x offset 0 (bytes-len x)".to_string(), false),
        ("function let cannot capture argument", "flag-result: Bool -> Int\n  flag-result value = if value then 1 else 0\n  use-flag: Bool -> Int\n  use-flag value = (let value = 0 in flag-result) value".to_string(), true),
        ("function let cannot repair wrong argument", "flag-result: Bool -> Int\n  flag-result value = if value then 1 else 0\n  bad: Int -> Int\n  bad value = (let value = True in flag-result) value".to_string(), false),
        ("strict let retains guarded equation", "offset: (extra <= total) => (total: Nat) -> (extra: Nat) -> { r: Nat | r + extra == total }\n  offset total extra = let result = total - extra in result".to_string(), true),
        ("strict let cannot invent result equation", "bad: (extra <= total) => (total: Nat) -> (extra: Nat) -> { r: Nat | r + extra == total + 1 }\n  bad total extra = let result = total - extra in result".to_string(), false),
        ("actual subtraction result equation", "offset: (extra <= total) => (total: Nat) -> (extra: Nat) -> { r: Nat | r + extra == total }\n  offset total extra = total - extra".to_string(), true),
        ("wrong subtraction result equation", "bad: (extra <= total) => (total: Nat) -> (extra: Nat) -> { r: Nat | r + extra == total + 1 }\n  bad total extra = total - extra".to_string(), false),
        ("guarded branch keeps actual equation", "offset: (total: Nat) -> (extra: Nat) -> Option ({ r: Nat | r + extra == total })\n  offset total extra = if extra <= total then Some (total - extra) else None".to_string(), true),
        ("guarded body cannot excuse missing call proof", "bad: (total: Nat) -> (extra: Nat) -> { r: Nat | r + extra == total }\n  bad total extra = total - extra".to_string(), false),
        ("guarded Nat predecessor", "previous: Nat -> Nat\n  previous n = if n == 0 then 0 else n - 1".to_string(), true),
        ("missing Nat subtraction precondition", "bad: Nat -> Nat\n  bad n = n - 1".to_string(), false),
        ("literal valid subtraction", "value: Nat\n  value = 7 - 2".to_string(), true),
        ("literal underflow refused", "bad: Nat\n  bad = 1 - 2".to_string(), false),
        ("zero exact subtraction", "value: Nat\n  value = 0 - 0".to_string(), true),
        ("wrong branch cannot discharge", "bad: Nat -> Nat\n  bad n = if n == 0 then n - 1 else 0".to_string(), false),
        ("two runtime arguments with ordering", "difference: Nat -> Nat -> Nat\n  difference x y = if y <= x then x - y else 0".to_string(), true),
        ("lexical unrestricted dictionary wins", "generic: (sub: Sub Nat) => Nat -> Nat\n  generic n = n - 1".to_string(), true),
        ("conditional dictionary cannot escape", "generic: forall a. (sub: Sub a) => a -> a -> a\n  generic x y = x - y\n  bad: Nat -> Nat\n  bad n = if n == 0 then 0 else generic n 1".to_string(), false),
        ("conditional partial application cannot erase guard", "bad: Nat -> Nat\n  bad = (-) 3".to_string(), false),
        ("shadowed value cannot borrow ordering", "bad: Nat -> Nat\n  bad n = if n == 0 then 0 else let n = (0: Nat) in n - 1".to_string(), false),
        ("conditional call preserves effects", "previous: forall r. ( [IO r] Nat) -> [IO r] Nat\n  previous f = let n = f in if n == 0 then 0 else n - 1".to_string(), true),
        ("conditional call cannot erase effects", "bad: forall r. ( [IO r] Nat) -> Unit -> Nat\n  bad f u = let n = f u in if n == 0 then 0 else n - 1".to_string(), false),
        ("ordinary Int subtraction stays unrestricted", "previous: Int -> Int\n  previous n = n - 1".to_string(), true),
    ];
    let mut requests = Vec::new();
    let mut oracle_errors = Vec::new();
    for (name, body, accepted) in cases {
        let source = format!("{body}\nmain: Int\nmain = 0\n");
        let actual = cinch::driver::check_sources(&source, "native-guarded-call-oracle.cinch");
        if actual.is_ok() != accepted { oracle_errors.push(format!("{name}: {}", actual.err().map_or("accepted".into(), |e| e.message))); }
        let element = "";
        requests.push(format!("{{\"name\":{},\"source\":{},\"element\":{},\"wanted\":{}}}", quote(name), quote(&source), quote(element), if accepted { 0 } else { 4 }));
    }

    // Imported user classes exercise canonical checked heads independently
    // of the built-in Sub spelling. Private measures retain declarations and
    // bodies while granting no public source name.
    let difference = "export Difference, subtract\nsignature Difference a\n  subtract: a -> a -> a\ninstance Difference_Nat: Difference Nat\n  subtract: (y <= x) => (x: Nat) -> (y: Nat) -> Nat\n  subtract x y = x\n";
    let stronger = difference.replace("y <= x", "y + 1 <= x");
    let measured = "export Use, use\nsize: Nat -> Nat\nsize n = n\nsignature Use a\n  use: a -> a\ninstance Use_Nat: Use Nat\n  use: (size x > 0) => (x: Nat) -> Nat\n  use x = x\n";
    for (variant, library) in [("custom", difference), ("stronger", stronger.as_str()), ("measure", measured)] {
        let (_, variants) = cinch::driver::check_sources_ifaces(&format!("{library}\n  import A\n  main: Int\n  main = 0\n"), "conditional-variant-provider.cinch").unwrap();
        let folder = dir.join(variant); std::fs::create_dir_all(&folder).unwrap();
        let mut entries = Vec::new();
        for iface in variants.iter().filter(|iface| iface.module != "Main") {
            let path = folder.join(format!("{}.cinchif", iface.module)); std::fs::write(&path, iface.to_json()).unwrap();
            entries.push(format!("[{},{},{}]", quote(&iface.module), quote(&iface.iface_hash()), quote(&path.display().to_string())));
        }
        entries.sort();
        std::fs::write(dir.join(format!("{variant}-interfaces.json")), format!("{{\"schema\":1,\"interfaces\":[{}]}}", entries.join(","))).unwrap();
    }
    for (name, variant, library, body, accepted) in [
        ("own declaring class and slot", "custom", difference, "value: Nat\n  value = subtract 0 0", true),
        ("same slot stronger actual precondition", "stronger", stronger.as_str(), "bad: Nat\n  bad = subtract 0 0", false),
        ("own class guarded arguments", "custom", difference, "previous: Nat -> Nat\n  previous n = if n == 0 then 0 else subtract n 1", true),
        ("private measure declaration closure", "measure", measured, "value: Int\n  value = 0", true),
        ("private measure cannot become source name", "measure", measured, "bad: Nat\n  bad = size 1", false),
    ] {
        let source = format!("import A\n{body}\nmain: Int\nmain = 0\n");
        let actual = cinch::driver::check_sources(&format!("{library}\n{source}"), "native-conditional-variant-oracle.cinch");
        if actual.is_ok() != accepted { oracle_errors.push(format!("{name}: {}", actual.err().map_or("accepted".into(), |e| e.message))); }
        requests.push(format!("{{\"name\":{},\"source\":{},\"element\":{},\"wanted\":{}}}", quote(name), quote(&source), quote(variant), if accepted { 0 } else { 4 }));
    }
    assert!(oracle_errors.is_empty(), "Native oracle differences: {oracle_errors:#?}");
    std::fs::write(dir.join("cases.json"), format!("[{}]", requests.join(","))).unwrap();
    let exe = common::build_executable(&dir, "Main.cinch", "guarded-calls").expect("compile independent Cinch refinement constructor elaborator");
    let result = std::process::Command::new(&exe).current_dir(&dir).output().unwrap();
    let report = common::read_output(&dir, "guarded-call-report.txt");
    assert_eq!(result.status.code(), Some(0), "project {}\n{report}\n{}", dir.display(), String::from_utf8_lossy(&result.stderr));
    common::cleanup(&dir);
}

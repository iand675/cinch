#[cfg(not(target_os = "wasi"))]
#[global_allocator]
static GLOBAL_ALLOC: mimalloc::MiMalloc = mimalloc::MiMalloc;

use cinch::driver::{driver_opts, DriverOptions, Mode, OutputFormat};
use std::path::PathBuf;
use std::process::exit;

const USAGE: &str = "\
cinch: bootstrap compiler for the safe language design

usage:
  cinch check <file.cinch> [--rebuild]         typecheck only
  cinch fix <file.cinch> [--strict]            verify and apply meta suggest_edit quickfixes
  cinch emit-ir <file.cinch> [--per-module] [-o <out.ll|out-dir>] [--rebuild]
  cinch emit-object <library.cinch> [-o <out.o>] [--object-roots <roots.json>] [--rebuild]
  cinch base-artifact [--out <dir>]  build (or find) the content-keyed base library
                                   artifact for the host and print its directory
  cinch build <file.cinch> [-o <out>] [--rebuild]
  cinch run <file.cinch> [args...] [--rebuild] compile and run; exit code is the program's
  cinch cxx <bindings.json> --out-dir <dir>  generate C++ bindings
  cinch cxx build <bindings.json> --out-dir <dir> [--godot-cpp <dir>]
                                   build native exports and classes
  cinch lsp                        run the language server over stdio
  cinch core emit <file.cinch> [--stage=<name>] [--target <triple>] [-o <out.core>]
                                   write the Core dump codegen consumes
  cinch core verify <file.core>    parse and re-check a Core dump
  cinch core diff <a.core> <b.core>
                                   report the first structural divergence
  cinch verify-prims <file.cinch...> [--policy=dev|jpl] [--checker=kernel|compiled]
                                   formally verify inline LLVM prim bodies
  cinch model inspect <file.cinch> [Machine] [--json] [--model-fail-on-capped]
                                   inspect state machines, domains, POR/symmetry, and contracts
  cinch model trace <file.cinch> <Machine> [--state N | --deadlock | --where <pred>]
                                   find shortest BFS trace with per-step field diffs
  cinch model dot <file.cinch> <Machine> [-o <out.dot>]
                                   export explored state transition graph as Graphviz DOT
  cinch hotpatch inspect|verify|bundle|watch|rollback ...
                                   inspect, verify, bundle, watch, and roll back live-patchable modules
                                   (alias: `cinch upgrade`)
  cinch watch check|build|run|serve|query ...
                                   Watchman-class file watcher and compiler reload-on-save
  cinch mutate [--verify | --tests] [--fn <name>] [--mutators <a,b>] [--json] <file.cinch>
                                   run compiler-driven mutation testing over proofs, models, and tests
  cinch doc extract <file.cinch> [--iface <cinchif>] [--legacy] [--out <json>]
  cinch doc render <file.cinch> [--iface <cinchif>] [--legacy] [--plain] [--out <markdown>]
  cinch doc html <root> [--out-dir <dir>] [--iface-dir <dir>] [--legacy] [--title <text>]
  cinch doc search <query> [--dir <root>] [--index <json>] [--legacy] [--limit <n>] [--json]
  cinch doc lookup <symbol> [--dir <root>] [--legacy] [--json]
  cinch doc index <root> [--legacy] [--out <json>]
  cinch doc test <root...> [--compiler <cinch>] [--legacy] [--match <text>]
  cinch doc markdown [<file.md>] [--out <html>]  highlight cinch fences on stdin or a file
  cinch doc highlight <file.cinch> [--out <html>]
  cinch repl                       interactive session in the current project
  cinch meta schema [--json] <file.cinch>
                                   every meta/*, compiler/* and user table/lattice
                                   with fields, types, keys and indices
  cinch meta query '<do-expr>' [--format table|json|csv] <file.cinch>
                                   read-only one-line query over the converged tables
  cinch meta inspect <scope/Table> [--filter key=val] <file.cinch>
                                   pretty-print a converged table or lattice
  cinch meta explain <Table> <key-or-row> <file.cinch>
                                   derivation proof tree for one row or lattice cell
  cinch meta stats [--explain-plan <rule>] <file.cinch>
                                   per-stratum iteration counts, row counts and join order
  cinch meta graph [--dot|--json|--strata] <file.cinch>
                                   table dependency graph, SCC strata and rule edges
  cinch meta diff <old.cpk> <new.cpk>   semantic diff of two CINCHPK1 artifacts
  cinch meta test <file.cinch>     run inline `meta test` declarations
  cinch jit <file.cinch>           JIT-compile and run (requires the jit feature)
  cinch jit --native-stage <stage-dir> [--runtime <library>] [--serve] <file.cinch> [-- <args>...]
                                   use a staged native compiler and prebuilt base
  cinch jit --package-object <package.o> [--package-dependency <dep.o>]... --call <symbol>
                                   load an installed package object and its
                                   dependency objects, then call one zero-arity
                                   unit (requires the jit feature)
  cinch pkg add NAME@VERSION | PATH_DIR | URL --git-rev REV
                                   install a registry, path, or git package
  cinch pkg add --path DIR | --git URL --git-rev REV
                                   install a local or git source explicitly
  cinch pkg install [--locked]     install the project package.toml / packages.toml dependencies

flags:
  -o <path>   the output path (emit-ir, emit-object and build)
  --object-roots <path>  concrete library variants demanded by a consumer
  --interface-package-only   omit optional unfoldings from the packed object
  --interface-package-private <module>  keep one object-only module in the packed ABI
  --package-object <path>  link an installed package object in check/emit-ir/build/run
  --dependency-checking interface|source  use package interfaces by default; source is an explicit comparison mode
  --package-module <module>  emit-object: build a package object defining <module> (repeatable)
  --shared              build a native shared library (without main)
  --native-object <path> link a native object/archive (repeatable)
  --opt-level <0|1|2|3>  clang's optimization level for build, run and
              emit-object (default 0 for build and run, 2 for emit-object)
  --max-simplifier-iterations <n>  the Core simplifier's pass cap over the
              specialized program (default 4; 0 disables the simplifier)
  --no-direct-dict-calls  keep a static dictionary projection plus its
              `__apply` call instead of a direct call to the method unit
  --no-saturate-partial  keep a partial application applied once as a
              closure plus an `__apply` instead of one saturated call
  --no-inline  turn off the simplifier's inliner, which copies a small
              callee's body to its site (on by default); driving still
              unfolds calls, and `#[inline(never)]` stops both
  --no-contify  keep a tail-only local continuation a closure rather than
              a join point
  --no-specialise-arguments  keep a call passing a known unit, closure or
              record of functions on the general callee
  --inline-model <threshold|benefit>  which site test the inliner uses: GHC's
              weighted-size-against-a-threshold, or Flambda 2's benefit
              against size (the default)
  --emit-interface-optimisations  include unfoldings in the checked .cpk
              package (emit-object does so by default)
  --interface-optimisations <package>  read the package's unfoldings and
              inline those units at this
              program's call sites; the units are not emitted here, so link
              the object the artifacts describe
  --no-stack-alloc  keep every allocation on the heap instead of building
              a non-escaping block in its activation's frame (the pass is
              on by default; with it off the IR is the pre-pass IR)
  --stack-frame-limit <bytes>  the most frame bytes one unit may reserve
              (default 16384); the rest of its allocations stay on the heap
  --escape-report  print the escape census after frame allocation: one row
              per class (frame-allocated, and every reason an allocation
              stayed on the heap) with its count, percentage and the payload
              bytes those allocations carry (CINCH_ESCAPE_REPORT=1 does the
              same; design/stack-allocation.md section 8)
  --no-reclaim  build the leak-everything baseline instead of the counted
              one: no ownership operation is emitted, so every block the
              program allocates stays live until exit (the same profile
              CINCH_RECLAIM=0 selects, as a flag; design/reclamation.md)
  --prim-verify <default|strict|lax|off>  formal verification strictness for
              `prim ... justify verify*` bodies (`CINCH_PRIM_VERIFY=...`):
              `lax` relaxes policy/missing-solver prereqs into honest
              `assumed` receipts while still failing on counterexamples;
              `off` skips provers altogether
  --lax-prim-verify  shorthand for `--prim-verify lax`
  --jpl       enforce the JPL strict safety & verification profile
  --deny-todo hard-reject unfinished `by todo` / `Proof.todo` proof holes
  --model-fail-on-capped  fail checking whenever any `machine` exploration hits
              `max_states` (`CINCH_MODEL_FAIL_ON_CAPPED=1`)
  --dump-core <stage>  also write build/<entry>.core at that pipeline point:
              checked (solved and elaborated are aliases), owned, or lowered
              (the default stage, and the exact code generation input); a
              non-default stage writes build/<entry>.<stage>.core, and
              `check` dumps the point it reaches, marked in @stage
  --rebuild   recompute a package-store entry that fails verification
              instead of failing the compile with the reason
  --target <triple>  the target to compile for: aarch64-apple-darwin,
              x86_64-apple-darwin, x86_64-unknown-linux-gnu,
              aarch64-unknown-linux-gnu, or wasm32-unknown-unknown (check
              and emit-ir work for all of them here; build needs the
              target's runtime archive, which for wasm32 is
              cargo build --target wasm32-unknown-unknown in seed/runtime)
  --runtime-archive <path>  the cinchruntime archive built for a foreign
              --target, which a cross build links
  --target-version <version>  the platform version package conditions see
  --print-link-plan  report every contribution to the final link
  --allow-raw-link NAME  consent to one package's raw link words
  --          everything after it is a program argument (run), so an
              argument that looks like a flag can still be passed

`run` forwards every word after the entry file to the program's own
command line, which the program reads with `process-args`
(effect/process).
";

fn main() {
    #[cfg(not(target_os = "wasi"))]
    unsafe {
        extern "C" {
            fn mi_option_set(option: libc::c_int, value: libc::c_long);
        }
        // mi_option_eager_commit = 3, mi_option_purge_delay = 15 (mimalloc v2)
        mi_option_set(3, 0);
        mi_option_set(15, 0);
    }
    let args: Vec<String> = std::env::args().skip(1).collect();
    if let Err(error) = cinch::base_artifact::validate_selection() {
        eprintln!("cinch: {error}");
        exit(1);
    }
    let (mode, rest): (Mode, &[String]) = match args.first().map(|s| s.as_str()) {
        Some("check") => (Mode::Check, &args[1..]),
        Some("fix") => {
            let mut strict = false;
            let mut file_arg: Option<&str> = None;
            for a in &args[1..] {
                match a.as_str() {
                    "--strict" => strict = true,
                    s if s.starts_with('-') => {
                        eprintln!("cinch fix: unknown option `{s}`");
                        eprintln!("usage: cinch fix [--strict] <file.cinch>");
                        exit(2);
                    }
                    _ => file_arg = Some(a),
                }
            }
            let Some(file) = file_arg else {
                eprintln!("usage: cinch fix [--strict] <file.cinch>");
                exit(2);
            };
            match cinch::driver::run_fix_for_file(std::path::Path::new(file), strict) {
                Ok(summary) => {
                    println!(
                        "cinch fix: applied {} fix(es) across {} file(s) (skipped {} unverified, {} overlapping)",
                        summary.applied,
                        summary.modified_files.len(),
                        summary.skipped_unverified,
                        summary.skipped_overlapping,
                    );
                    exit(0);
                }
                Err(e) => {
                    eprintln!("cinch fix: {e}");
                    exit(1);
                }
            }
        }
        Some("emit-ir") => (Mode::EmitIr, &args[1..]),
        Some("emit-object") => (Mode::EmitObject, &args[1..]),
        Some("build") => (Mode::Build, &args[1..]),
        Some("run") => (Mode::Run, &args[1..]),
        Some("core") => exit(cinch::driver::core_cli(&args[1..])),
        Some("base-artifact") => exit(cinch::base_artifact::cli(&args[1..])),
        Some("verify-prims") => exit(cinch::prim_verify::cli(&args[1..])),
        Some("verify-codegen") => exit(cinch::prim_verify::cli_verify_codegen(&args[1..])),
        Some("model") => exit(cinch::model_cli::cli(&args[1..])),
        Some("hotpatch") | Some("upgrade") => exit(cinch::hotpatch_cli::cli(&args[1..])),
        Some("watch") => exit(cinch::watch_cli::cli(&args[1..])),
        Some("mutate") => exit(cinch::mutate::cli(&args[1..])),
        Some("cxx") => exit(cinch::cxx::cli(&args[1..])),
        Some("doc") => exit(cinch::cinchdoc::cli(&args[1..])),
        Some("repl") => {
            if let Err(error) = cinch::repl::run() {
                eprintln!("cinch repl: {error}");
                exit(1);
            }
            exit(0);
        }
        Some("pkg") => exit(cinch::pkg::cli(&args[1..])),
        Some("test") | Some("meta") => {
            if args.first().map(|s| s.as_str()) == Some("meta") {
                match args.get(1).map(|s| s.as_str()) {
                    Some("graph") => {
                        let mut fmt = cinch::driver::MetaGraphFormat::Text;
                        let mut file_arg: Option<&str> = None;
                        for a in &args[2..] {
                            match a.as_str() {
                                "--dot" => fmt = cinch::driver::MetaGraphFormat::Dot,
                                "--json" => fmt = cinch::driver::MetaGraphFormat::Json,
                                "--strata" => fmt = cinch::driver::MetaGraphFormat::Strata,
                                s if s.starts_with('-') => {
                                    eprintln!("cinch meta graph: unknown option `{s}`");
                                    eprintln!("usage: cinch meta graph [--dot|--json|--strata] <file.cinch>");
                                    exit(2);
                                }
                                _ => file_arg = Some(a),
                            }
                        }
                        let Some(file) = file_arg else {
                            eprintln!("usage: cinch meta graph [--dot|--json|--strata] <file.cinch>");
                            exit(2);
                        };
                        match cinch::driver::run_meta_graph_for_file_fmt(std::path::Path::new(file), fmt) {
                            Ok(rendered) => {
                                println!("{rendered}");
                                exit(0);
                            }
                            Err(e) => {
                                eprintln!("cinch meta graph: {e}");
                                exit(1);
                            }
                        }
                    }
                    Some("schema") | Some("query") | Some("inspect") | Some("explain")
                    | Some("stats") | Some("diff") => exit(cinch::meta_cli::cli(&args[1..])),
                    Some("test") => {}
                    _ => {
                        eprintln!(
                            "usage: cinch meta <schema|query|inspect|explain|stats|graph|diff|test> ..."
                        );
                        exit(2);
                    }
                }
            }
            let sub = if args.first().map(|s| s.as_str()) == Some("meta") {
                &args[2..]
            } else {
                &args[1..]
            };
            let mut file_arg: Option<&str> = None;
            let mut idx = 0usize;
            while idx < sub.len() {
                match sub[idx].as_str() {
                    "--meta" => {}
                    other if !other.starts_with('-') => file_arg = Some(other),
                    _ => {}
                }
                idx += 1;
            }
            let Some(file) = file_arg else {
                eprintln!("usage: cinch test [--meta] <file.cinch> | cinch meta test <file.cinch>");
                exit(2);
            };
            match cinch::driver::run_meta_tests_for_file(std::path::Path::new(file), None) {
                Ok(results) => {
                    let mut failed = 0usize;
                    for r in &results {
                        if r.passed {
                            println!("meta test {}.{}: ok", r.module, r.name);
                        } else {
                            failed += 1;
                            eprintln!(
                                "meta test {}.{}: FAILED{}",
                                r.module,
                                r.name,
                                r.message.as_deref().map(|m| format!(": {m}")).unwrap_or_default()
                            );
                        }
                    }
                    if results.is_empty() {
                        println!("meta test: 0 tests found in {file}");
                    } else {
                        println!("meta test: {} passed, {} failed", results.len() - failed, failed);
                    }
                    exit(if failed > 0 { 1 } else { 0 });
                }
                Err(error) => {
                    eprintln!("cinch meta test: {error}");
                    exit(1);
                }
            }
        }
        Some("jit") => {
            #[cfg(all(feature = "jit", any(target_os = "macos", target_os = "linux")))]
            if args.get(1).is_some_and(|word| word == "--native-stage") {
                exit(cinch::native_jit::cli(&args[2..]));
            }
            #[cfg(feature = "jit")]
            {
                let mut file: Option<&str> = None;
                let mut object: Option<&str> = None;
                let mut dependencies: Vec<PathBuf> = Vec::new();
                let mut symbol: Option<&str> = None;
                let mut i = 1;
                while i < args.len() {
                    match args[i].as_str() {
                        "--package-object" => {
                            i += 1;
                            match args.get(i) {
                                Some(path) => object = Some(path),
                                None => {
                                    eprintln!("cinch jit: --package-object needs a path");
                                    exit(2);
                                }
                            }
                        }
                        "--package-dependency" => {
                            i += 1;
                            match args.get(i) {
                                Some(path) => dependencies.push(PathBuf::from(path)),
                                None => {
                                    eprintln!("cinch jit: --package-dependency needs a path");
                                    exit(2);
                                }
                            }
                        }
                        "--call" => {
                            i += 1;
                            match args.get(i) {
                                Some(name) => symbol = Some(name),
                                None => {
                                    eprintln!("cinch jit: --call needs a unit symbol");
                                    exit(2);
                                }
                            }
                        }
                        other if other.starts_with("--") => {
                            eprintln!("cinch jit: unknown flag {other}");
                            exit(2);
                        }
                        other => {
                            if file.is_some() {
                                eprintln!("cinch jit: takes one source file");
                                exit(2);
                            }
                            file = Some(other);
                        }
                    }
                    i += 1;
                }
                match (file, object, symbol) {
                    (Some(file), None, None) => {
                        match cinch::driver::jit_file(std::path::Path::new(file)) {
                            Ok(code) => exit(code),
                            Err(error) => {
                                eprintln!("cinch: {error}");
                                exit(1);
                            }
                        }
                    }
                    (None, Some(object), Some(symbol)) => {
                        match cinch::driver::jit_package_symbol(
                            std::path::Path::new(object),
                            &dependencies,
                            symbol,
                        ) {
                            Ok(value) => {
                                println!("{value}");
                                exit(0);
                            }
                            Err(error) => {
                                eprintln!("cinch: {error}");
                                exit(1);
                            }
                        }
                    }
                    (Some(_), Some(_), _) => {
                        eprintln!(
                            "cinch jit: a source program and an installed package object cannot share one engine while the program still compiles its dependency sources"
                        );
                        exit(2);
                    }
                    (None, Some(_), None) => {
                        eprintln!("cinch jit: --package-object needs --call SYMBOL");
                        exit(2);
                    }
                    _ => {
                        eprintln!("cinch jit: needs a source file, or --package-object and --call");
                        exit(2);
                    }
                }
            }
            #[cfg(not(feature = "jit"))]
            {
                eprintln!("cinch: this build was compiled without the jit feature");
                exit(2);
            }
        }
        Some("proof-state") => {
            let mut file_arg: Option<String> = None;
            let mut want_json = false;
            let mut filter_line: Option<usize> = None;
            let mut idx = 1usize;
            while idx < args.len() {
                match args[idx].as_str() {
                    "--json" => want_json = true,
                    "--line" => {
                        idx += 1;
                        if let Some(v) = args.get(idx).and_then(|s| s.parse::<usize>().ok()) {
                            filter_line = Some(v);
                        }
                    }
                    other if !other.starts_with('-') => file_arg = Some(other.to_string()),
                    _ => {}
                }
                idx += 1;
            }
            let Some(path) = file_arg else {
                eprintln!("usage: cinch proof-state <file.cinch> [--line N] [--json]");
                exit(2);
            };
            let source = match std::fs::read_to_string(&path) {
                Ok(s) => s,
                Err(e) => {
                    eprintln!("cinch proof-state: cannot read `{path}`: {e}");
                    exit(1);
                }
            };
            let p = std::path::Path::new(&path);
            let root = p.parent().unwrap_or_else(|| std::path::Path::new("."));
            let key = p
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or(&path)
                .to_string();
            let mut analysis = cinch::analysis::Analysis::new(root);
            analysis.set_document(&key, &source);
            let report = analysis.update();
            let mut goals: Vec<(usize, usize, String, String)> = Vec::new();
            for d in &report.diagnostics {
                let line = d.line as usize;
                let col = d.col as usize;
                if filter_line.is_some_and(|fl| fl != line) {
                    continue;
                }
                let sev = match d.severity {
                    cinch::analysis::Severity::Error => "failed",
                    cinch::analysis::Severity::Warning => "todo",
                    cinch::analysis::Severity::Information => "info",
                };
                goals.push((line, col, sev.to_string(), d.message.clone()));
            }
            if want_json {
                println!("{{");
                println!("  \"file\": {:?},", path);
                println!("  \"ok\": {},", goals.iter().all(|(_, _, s, _)| s != "failed"));
                println!("  \"obligations\": [");
                for (i, (line, col, status, msg)) in goals.iter().enumerate() {
                    let comma = if i + 1 < goals.len() { "," } else { "" };
                    println!(
                        "    {{\"line\": {line}, \"col\": {col}, \"status\": {:?}, \"message\": {:?}}}{comma}",
                        status, msg
                    );
                }
                println!("  ]");
                println!("}}");
            } else if goals.is_empty() {
                println!("proof-state {path}: all proofs verified (0 open goals)");
            } else {
                println!("proof-state {path}: {} obligation(s):", goals.len());
                for (line, col, status, msg) in &goals {
                    println!("  {path}:{line}:{col} [{status}] {msg}");
                }
            }
            exit(if goals.iter().any(|(_, _, s, _)| s == "failed") { 1 } else { 0 });
        }
        Some("lsp") => {
            // The language server over stdio (LSP's standard transport):
            // the same `LspServer` the REPL analysis layer and the
            // tooling driver share, driven by framed JSON-RPC on
            // stdin/stdout.
            let stdin = std::io::stdin();
            let stdout = std::io::stdout();
            let mut server = cinch::lsp::LspServer::new();
            if let Err(e) = server.run(std::io::BufReader::new(stdin.lock()), stdout.lock()) {
                eprintln!("cinch: {e}");
                exit(1);
            }
            exit(0);
        }
        _ => {
            eprint!("{USAGE}");
            exit(2);
        }
    };
    let mut file: Option<&str> = None;
    let mut out: Option<&str> = None;
    let mut opts = DriverOptions::default();
    let mut i = 0;
    while i < rest.len() {
        match rest[i].as_str() {
            "--interface-package-only" => opts.interface_package_only = true,
            "--package-module" if mode == Mode::EmitObject => {
                i += 1;
                match rest.get(i) {
                    Some(module) => opts.emit_modules.push(module.to_string()),
                    None => {
                        eprintln!("cinch: --package-module needs a module name");
                        exit(2);
                    }
                }
            }
            "--dependency-checking" => {
                i += 1;
                opts.dependency_checking = match rest.get(i).map(String::as_str) {
                    Some("source") => cinch::driver::DependencyChecking::Source,
                    Some("interface") => cinch::driver::DependencyChecking::Interface,
                    _ => {
                        eprintln!("cinch: --dependency-checking needs `source` or `interface`");
                        exit(2);
                    }
                };
            }
            "--lowering-scope" => {
                i += 1;
                match rest.get(i).and_then(|text| cinch::interface::LoweringScope::parse(text)) {
                    Some(scope) => opts.lowering_scope = Some(scope),
                    None => {
                        eprintln!("cinch: --lowering-scope needs `local`, `module` or `whole`");
                        exit(2);
                    }
                }
            }
            "--interface-package-private" => {
                i += 1;
                let Some(module) = rest.get(i).filter(|name| !name.starts_with('-')) else {
                    eprintln!("cinch: --interface-package-private needs a module name");
                    exit(2);
                };
                if opts.interface_package_private.replace(module.clone()).is_some() {
                    eprintln!("cinch: --interface-package-private accepts one module");
                    exit(2);
                }
            }
            "--object-roots" => {
                i += 1;
                let Some(path) = rest.get(i) else {
                    eprintln!("cinch: --object-roots needs a path");
                    exit(2)
                };
                let text = std::fs::read_to_string(path).unwrap_or_else(|e| {
                    eprintln!("cinch: {path}: {e}");
                    exit(2)
                });
                opts.object_roots =
                    cinch::specialize::parse_object_roots(&text).unwrap_or_else(|e| {
                        eprintln!("cinch: {e}");
                        exit(2)
                    });
            }
            "-o" => {
                i += 1;
                match rest.get(i) {
                    Some(o) => out = Some(o),
                    None => {
                        eprintln!("cinch: -o needs a path");
                        exit(2);
                    }
                }
            }
            "--per-module" => {
                if mode != Mode::EmitIr {
                    eprintln!("cinch: --per-module applies to emit-ir");
                    exit(2);
                }
                opts.per_module = true;
            }
            "--rebuild" => opts.rebuild_store = true,
            "--dump-core" => {
                i += 1;
                match rest.get(i).map(String::as_str) {
                    Some(name) => match cinch::coretext::Stage::parse(name) {
                        Some(stage) => opts.dump_core = Some(stage),
                        None => {
                            eprintln!(
                                "cinch: --dump-core takes one of {}",
                                cinch::coretext::Stage::spellings().join(", ")
                            );
                            exit(2);
                        }
                    },
                    None => {
                        eprintln!("cinch: --dump-core needs a stage");
                        exit(2);
                    }
                }
            }
            other if other.starts_with("--dump-core=") => {
                let name = &other["--dump-core=".len()..];
                match cinch::coretext::Stage::parse(name) {
                    Some(stage) => opts.dump_core = Some(stage),
                    None => {
                        eprintln!(
                            "cinch: --dump-core takes one of {}",
                            cinch::coretext::Stage::spellings().join(", ")
                        );
                        exit(2);
                    }
                }
            }
            "--max-simplifier-iterations" => {
                i += 1;
                match rest.get(i).and_then(|n| n.parse::<u32>().ok()) {
                    Some(n) => opts.max_simplifier_iterations = Some(n),
                    None => {
                        eprintln!("cinch: --max-simplifier-iterations needs a non-negative count");
                        exit(2);
                    }
                }
            }
            "--no-direct-dict-calls" => opts.no_direct_dict_calls = true,
            "--no-saturate-partial" => opts.no_saturate_partial = true,
            "--no-inline" => opts.no_inline = true,
            "--no-contify" => opts.no_contify = true,
            "--no-specialise-arguments" => opts.no_specialise_arguments = true,
            "--inline-model" => {
                i += 1;
                match rest.get(i).map(String::as_str) {
                    Some(v @ ("threshold" | "benefit")) => {
                        opts.inline_model = Some(v.to_string());
                    }
                    _ => {
                        eprintln!("cinch: --inline-model needs `threshold` or `benefit`");
                        exit(2);
                    }
                }
            }
            "--interface-optimisations" => {
                i += 1;
                match rest.get(i) {
                    Some(path) => opts.interface_optimisations = Some(PathBuf::from(path)),
                    None => {
                        eprintln!("cinch: --interface-optimisations needs a manifest path");
                        exit(2);
                    }
                }
            }
            "--emit-interface-optimisations" => opts.emit_interface_optimisations = true,
            "--no-reclaim" => opts.no_reclaim = true,
            "--no-query-cache" => opts.no_query_cache = true,
            "--no-runtime-dispatch" => opts.no_runtime_dispatch = true,
            "--target-cpu=native" => opts.target_cpu_native = true,
            "--target-cpu" => {
                i += 1;
                match rest.get(i).map(String::as_str) {
                    Some("native") => opts.target_cpu_native = true,
                    Some("generic") | Some("baseline") => opts.target_cpu_native = false,
                    _ => {
                        eprintln!("cinch: --target-cpu expects `native` or `generic`");
                        exit(2);
                    }
                }
            }
            "--lax-prim-verify" => opts.prim_verify = Some(cinch::prim_verify::PrimVerifyMode::Lax),
            "--jpl" => opts.jpl = true,
            "--deny-todo" => opts.deny_todo = true,
            "--model-fail-on-capped" => opts.model_fail_on_capped = true,
            "--replay-only" => opts.replay_only = true,
            "--proof-cache" => {
                i += 1;
                match rest.get(i) {
                    Some(path) => opts.proof_cache = Some(PathBuf::from(path)),
                    None => {
                        eprintln!("cinch: --proof-cache needs a directory path");
                        exit(2);
                    }
                }
            }
            s if s.starts_with("--proof-cache=") => {
                opts.proof_cache = Some(PathBuf::from(&s["--proof-cache=".len()..]));
            }
            "--prim-verify" => {
                i += 1;
                match rest.get(i).and_then(|v| cinch::prim_verify::PrimVerifyMode::parse(v)) {
                    Some(m) => opts.prim_verify = Some(m),
                    None => {
                        eprintln!("cinch: --prim-verify needs one of `default`, `strict`, `lax`, or `off`");
                        exit(2);
                    }
                }
            }
            s if s.starts_with("--prim-verify=") => {
                let v = &s["--prim-verify=".len()..];
                match cinch::prim_verify::PrimVerifyMode::parse(v) {
                    Some(m) => opts.prim_verify = Some(m),
                    None => {
                        eprintln!("cinch: --prim-verify needs one of `default`, `strict`, `lax`, or `off`");
                        exit(2);
                    }
                }
            }
            "--no-stack-alloc" => opts.no_stack_alloc = true,
            "--array-report" => opts.array_report = true,
            "--array-report-json" => opts.array_report_json = true,
            "--array-target" => {
                i += 1;
                match rest.get(i).map(String::as_str) {
                    Some(v) if cinch::array_ir::ArrayTarget::from_str(v).is_some() => {
                        opts.array_target = Some(v.to_string());
                    }
                    _ => {
                        eprintln!(
                            "cinch: --array-target takes one of {}",
                            cinch::array_ir::ArrayTarget::all_names()
                        );
                        exit(2);
                    }
                }
            }
            other if other.starts_with("--array-target=") => {
                let v = &other["--array-target=".len()..];
                if cinch::array_ir::ArrayTarget::from_str(v).is_some() {
                    opts.array_target = Some(v.to_string());
                } else {
                    eprintln!(
                        "cinch: --array-target takes one of {}",
                        cinch::array_ir::ArrayTarget::all_names()
                    );
                    exit(2);
                }
            }
            "--array-report-out" => {
                i += 1;
                match rest.get(i) {
                    Some(p) => opts.array_report_out = Some(PathBuf::from(p)),
                    None => {
                        eprintln!("cinch: --array-report-out needs a path");
                        exit(2);
                    }
                }
            }
            "--array-kernels-out" => {
                i += 1;
                match rest.get(i) {
                    Some(p) => opts.array_kernels_out = Some(PathBuf::from(p)),
                    None => {
                        eprintln!("cinch: --array-kernels-out needs a path");
                        exit(2);
                    }
                }
            }
            "--stack-frame-limit" => {
                i += 1;
                match rest.get(i).and_then(|n| n.parse::<u64>().ok()) {
                    Some(n) => opts.stack_frame_limit = Some(n),
                    None => {
                        eprintln!("cinch: --stack-frame-limit needs a byte count");
                        exit(2);
                    }
                }
            }
            "--escape-report" => opts.escape_report = true,
            "--format" => {
                i += 1;
                match rest.get(i).map(|s| s.as_str()) {
                    Some("text") => opts.format = OutputFormat::Text,
                    Some("sarif") => opts.format = OutputFormat::Sarif,
                    _ => {
                        eprintln!("cinch: --format takes `text` or `sarif`");
                        exit(2);
                    }
                }
            }
            other if other.starts_with("--format=") => {
                match &other["--format=".len()..] {
                    "text" => opts.format = OutputFormat::Text,
                    "sarif" => opts.format = OutputFormat::Sarif,
                    _ => {
                        eprintln!("cinch: --format takes `text` or `sarif`");
                        exit(2);
                    }
                }
            }
            "--print-link-plan" => opts.print_link_plan = true,
            "--allow-raw-link" => {
                i += 1;
                match rest.get(i) {
                    Some(name) => opts.allow_raw_link.push(name.to_string()),
                    None => {
                        eprintln!("cinch: --allow-raw-link needs a package name");
                        exit(2);
                    }
                }
            }
            "--target" => {
                i += 1;
                match rest.get(i) {
                    Some(triple) => opts.target = Some(triple.to_string()),
                    None => {
                        eprintln!("cinch: --target needs a triple such as aarch64-apple-darwin");
                        exit(2);
                    }
                }
            }
            "--shared" => opts.shared = true,
            "--native-object" => {
                i += 1;
                match rest.get(i) {
                    Some(path) => opts.native_objects.push(PathBuf::from(path)),
                    None => { eprintln!("cinch: --native-object needs a path"); exit(2); }
                }
            }
            "--runtime-archive" => {
                i += 1;
                match rest.get(i) {
                    Some(path) => opts.runtime_archive = Some(PathBuf::from(path)),
                    None => {
                        eprintln!("cinch: --runtime-archive needs a path to libcinchruntime.a");
                        exit(2);
                    }
                }
            }
            "--opt-level" => {
                if !matches!(mode, Mode::Build | Mode::Run | Mode::EmitObject) {
                    eprintln!("cinch: --opt-level applies to build, run and emit-object");
                    exit(2);
                }
                i += 1;
                match rest.get(i).and_then(|level| level.parse::<u8>().ok()).filter(|level| *level <= 3) {
                    Some(level) => opts.opt_level = Some(level),
                    None => {
                        eprintln!("cinch: --opt-level needs 0, 1, 2 or 3");
                        exit(2);
                    }
                }
            }
            "--target-version" => {
                i += 1;
                match rest.get(i) {
                    Some(version) => opts.target_version = Some(version.to_string()),
                    None => {
                        eprintln!("cinch: --target-version needs a version such as 14.0");
                        exit(2);
                    }
                }
            }
            "--package-object" if matches!(mode, Mode::Check | Mode::EmitIr | Mode::EmitObject | Mode::Build | Mode::Run) => {
                i += 1;
                match rest.get(i) {
                    Some(path) => opts.package_objects.push(PathBuf::from(path)),
                    None => {
                        eprintln!("cinch: --package-object needs a path");
                        exit(2);
                    }
                }
            }
            // Everything after `--` is the run program's own argument
            // list, verbatim: `cinch run prog.cinch -- --rebuild x`.
            "--" => {
                opts.program_args.extend(rest[i + 1..].iter().cloned());
                break;
            }
            f if file.is_none() => file = Some(f),
            // After the entry file, a word that is not one of the flags
            // above belongs to the program `run` executes. `--` is the
            // escape for a program argument that looks like a flag.
            other => opts.program_args.push(other.to_string()),
        }
        i += 1;
    }
    let Some(file) = file else {
        eprint!("{USAGE}");
        exit(2);
    };
    match driver_opts(
        mode,
        std::path::Path::new(file),
        out.map(std::path::Path::new),
        &opts,
    ) {
        Ok(code) => {
            let _ = std::io::Write::flush(&mut std::io::stdout());
            exit(code);
        }
        Err(e) => {
            let _ = std::io::Write::flush(&mut std::io::stdout());
            eprintln!("cinch: {e}");
            exit(1);
        }
    }
}

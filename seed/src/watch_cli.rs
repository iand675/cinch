//! Watchman-class `cinch watch` CLI: reload-on-save for typechecking,
//! native builds, live process restarts, tests, resident incremental
//! `--serve-stream` compilation, and Watchman-style filesystem queries.

use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::Instant;

use crate::driver::{driver_opts, DriverOptions, Mode};
use crate::watch_engine::{start_watcher, EntryType, WatchConfig, WatchExpr};

const WATCH_USAGE: &str = "\
cinch watch: Watchman-class file watching & reload-on-save

usage:
  cinch watch check <file.cinch> [options]
      Type-check immediately and on every settled file save.
  cinch watch build <file.cinch> [-o <out>] [options]
      Rebuild native binary (or --shared library) on every save.
  cinch watch run <file.cinch> [options] [-- <args>...]
      Compile and run, restarting the child process cleanly on every save.
  cinch watch serve <file.cinch> --stage <stage-dir> [-o <out.ll>] [options]
      Drive the self-hosted compiler's resident incremental `--serve-stream`
      server directly from kernel file notifications (fastest reload-on-save).
  cinch watch query <root> [--since <clock>] [--suffix <ext>] [--glob <pat>]
                    [--sync-ms <N>] [--wait] [--max-events <N>] [--json]
      Watchman-style filesystem clock, cookie sync, delta query, and stream.

options:
  --root <dir>             root directory to watch (default: entry file's directory)
  --settle-ms <N>          debounce settle window in ms (default: 30)
  --max-settle-ms <N>      maximum settle cap in ms (default: 500)
  --suffix <ext>           watch files with suffix (repeatable; default: cinch,cinchpkg)
  --glob <pattern>         watch files matching glob (repeatable)
  --dir <rel-dir>          restrict watch query to subdirectory
  --ignore <dir-or-glob>   add extra ignore directory or glob (repeatable)
  --no-default-ignores     do not ignore .git/.jj/target/editor swap files
  --no-content-dedup       trigger even when saved file bytes are identical
  --opt-level <0..3>       clang optimization level for build/run
  --shared                 build shared library in `watch build`
  --native-object <path>   link extra native object/archive (repeatable)
  --interfaces <path>      packed .cpk or manifest for `watch serve`
  --objects <path>         objects.json provider config for `watch serve`
  --clear                  clear terminal before each reload cycle
  --json                   emit machine-readable JSONL reload events
  --max-cycles <N>         stop cleanly after N reload cycles (for CI/scripting)
  --timeout-ms <N>         exit cleanly if idle for N ms (for CI/scripting)
";

#[derive(Default)]
struct WatchCliArgs {
    sub: String,
    target: Option<PathBuf>,
    root: Option<PathBuf>,
    out: Option<PathBuf>,
    stage_dir: Option<PathBuf>,
    interfaces: Option<PathBuf>,
    objects: Option<PathBuf>,
    since: String,
    sync_ms: Option<u64>,
    wait_stream: bool,
    settle_ms: u64,
    max_settle_ms: u64,
    ignore_unchanged_content: bool,
    use_default_ignores: bool,
    suffixes: Vec<String>,
    globs: Vec<String>,
    dir_filter: Option<String>,
    extra_ignores: Vec<String>,
    opt_level: Option<u8>,
    shared: bool,
    native_objects: Vec<PathBuf>,
    clear: bool,
    as_json: bool,
    max_cycles: Option<usize>,
    timeout_ms: Option<u64>,
    prog_args: Vec<String>,
}

pub fn cli(args: &[String]) -> i32 {
    if args.is_empty() || matches!(args[0].as_str(), "-h" | "--help" | "help") {
        print!("{WATCH_USAGE}");
        return 0;
    }
    let parsed = match parse_args(args) {
        Ok(a) => a,
        Err(code) => return code,
    };
    match parsed.sub.as_str() {
        "check" => run_watch_compile(parsed, CompileKind::Check),
        "build" => run_watch_compile(parsed, CompileKind::Build),
        "run" => run_watch_compile(parsed, CompileKind::Run),
        "serve" => run_watch_serve(parsed),
        "query" => run_watch_query(parsed),
        other => {
            eprintln!("cinch watch: unknown subcommand `{other}`\n\n{WATCH_USAGE}");
            2
        }
    }
}

fn parse_args(args: &[String]) -> Result<WatchCliArgs, i32> {
    let mut cfg = WatchCliArgs {
        sub: args[0].clone(),
        settle_ms: 30,
        max_settle_ms: 500,
        ignore_unchanged_content: true,
        use_default_ignores: true,
        ..WatchCliArgs::default()
    };
    let mut i = 1usize;
    while i < args.len() {
        let arg = args[i].as_str();
        if arg == "--" {
            cfg.prog_args.extend(args[i + 1..].iter().cloned());
            break;
        }
        match arg {
            "-h" | "--help" => {
                print!("{WATCH_USAGE}");
                return Err(0);
            }
            "--root" => {
                i += 1;
                cfg.root = Some(PathBuf::from(args.get(i).ok_or(2)?));
            }
            "-o" | "--out" => {
                i += 1;
                cfg.out = Some(PathBuf::from(args.get(i).ok_or(2)?));
            }
            "--stage" => {
                i += 1;
                cfg.stage_dir = Some(PathBuf::from(args.get(i).ok_or(2)?));
            }
            "--interfaces" => {
                i += 1;
                cfg.interfaces = Some(PathBuf::from(args.get(i).ok_or(2)?));
            }
            "--objects" => {
                i += 1;
                cfg.objects = Some(PathBuf::from(args.get(i).ok_or(2)?));
            }
            "--since" => {
                i += 1;
                cfg.since = args.get(i).ok_or(2)?.clone();
            }
            "--sync-ms" => {
                i += 1;
                cfg.sync_ms = Some(args.get(i).ok_or(2)?.parse::<u64>().map_err(|_| 2)?);
            }
            "--wait" => cfg.wait_stream = true,
            "--settle-ms" => {
                i += 1;
                cfg.settle_ms = args.get(i).ok_or(2)?.parse::<u64>().map_err(|_| 2)?;
            }
            "--max-settle-ms" => {
                i += 1;
                cfg.max_settle_ms = args.get(i).ok_or(2)?.parse::<u64>().map_err(|_| 2)?;
            }
            "--suffix" => {
                i += 1;
                for s in args.get(i).ok_or(2)?.split(',') {
                    let t = s.trim();
                    if !t.is_empty() {
                        cfg.suffixes.push(t.to_string());
                    }
                }
            }
            "--glob" => {
                i += 1;
                cfg.globs.push(args.get(i).ok_or(2)?.clone());
            }
            "--dir" => {
                i += 1;
                cfg.dir_filter = Some(args.get(i).ok_or(2)?.clone());
            }
            "--ignore" => {
                i += 1;
                cfg.extra_ignores.push(args.get(i).ok_or(2)?.clone());
            }
            "--no-default-ignores" => cfg.use_default_ignores = false,
            "--no-content-dedup" => cfg.ignore_unchanged_content = false,
            "--opt-level" => {
                i += 1;
                let lvl = args.get(i).ok_or(2)?.parse::<u8>().map_err(|_| 2)?;
                if lvl > 3 {
                    eprintln!("cinch watch: --opt-level must be 0..=3");
                    return Err(2);
                }
                cfg.opt_level = Some(lvl);
            }
            "--shared" => cfg.shared = true,
            "--native-object" => {
                i += 1;
                cfg.native_objects.push(PathBuf::from(args.get(i).ok_or(2)?));
            }
            "--clear" => cfg.clear = true,
            "--json" => cfg.as_json = true,
            "--max-cycles" | "--max-events" => {
                i += 1;
                cfg.max_cycles = Some(args.get(i).ok_or(2)?.parse::<usize>().map_err(|_| 2)?);
            }
            "--timeout-ms" => {
                i += 1;
                cfg.timeout_ms = Some(args.get(i).ok_or(2)?.parse::<u64>().map_err(|_| 2)?);
            }
            other if other.starts_with('-') => {
                eprintln!("cinch watch {}: unknown flag `{other}`", cfg.sub);
                return Err(2);
            }
            other => {
                if cfg.target.is_some() {
                    eprintln!("cinch watch {}: unexpected extra argument `{other}`", cfg.sub);
                    return Err(2);
                }
                cfg.target = Some(PathBuf::from(other));
            }
        }
        i += 1;
    }
    Ok(cfg)
}

fn build_watch_config(args: &WatchCliArgs) -> WatchConfig {
    let mut cfg = WatchConfig {
        settle_ms: args.settle_ms,
        max_settle_ms: args.max_settle_ms,
        ignore_unchanged_content: args.ignore_unchanged_content,
        use_default_ignores: args.use_default_ignores,
        ..WatchConfig::default()
    };
    for ig in &args.extra_ignores {
        if ig.contains('*') || ig.contains('?') || ig.contains('[') {
            cfg.extra_ignore_globs.push(ig.clone());
        } else {
            cfg.extra_ignore_dirs.push(ig.trim_end_matches('/').to_string());
        }
    }
    cfg
}

fn build_filter_expr(args: &WatchCliArgs, default_cinch_sources: bool) -> WatchExpr {
    let mut terms = vec![WatchExpr::Type(EntryType::File)];
    if !args.suffixes.is_empty() {
        if args.suffixes.len() == 1 {
            terms.push(WatchExpr::Suffix(args.suffixes[0].clone()));
        } else {
            terms.push(WatchExpr::AnyOf(
                args.suffixes.iter().cloned().map(WatchExpr::Suffix).collect(),
            ));
        }
    } else if args.globs.is_empty() && default_cinch_sources {
        terms.push(WatchExpr::AnyOf(vec![
            WatchExpr::Suffix("cinch".into()),
            WatchExpr::Suffix("cinchpkg".into()),
        ]));
    }
    if !args.globs.is_empty() {
        if args.globs.len() == 1 {
            terms.push(WatchExpr::Glob(args.globs[0].clone()));
        } else {
            terms.push(WatchExpr::AnyOf(
                args.globs.iter().cloned().map(WatchExpr::Glob).collect(),
            ));
        }
    }
    if let Some(dir) = &args.dir_filter {
        terms.push(WatchExpr::DirName(dir.clone()));
    }
    if terms.len() == 1 {
        terms.pop().unwrap()
    } else {
        WatchExpr::AllOf(terms)
    }
}

fn resolve_watch_root(args: &WatchCliArgs, entry: &Path) -> PathBuf {
    if let Some(r) = &args.root {
        return r.clone();
    }
    let parent = entry.parent().unwrap_or_else(|| Path::new("."));
    if parent.as_os_str().is_empty() {
        PathBuf::from(".")
    } else {
        parent.to_path_buf()
    }
}

#[derive(Clone, Copy)]
enum CompileKind {
    Check,
    Build,
    Run,
}

fn run_watch_compile(args: WatchCliArgs, kind: CompileKind) -> i32 {
    let Some(entry) = args.target.clone() else {
        eprintln!("cinch watch {}: missing <file.cinch>", args.sub);
        return 2;
    };
    let root = resolve_watch_root(&args, &entry);
    let wcfg = build_watch_config(&args);
    let expr = build_filter_expr(&args, true);
    let watcher = match start_watcher(&root, wcfg) {
        Ok(w) => w,
        Err(e) => {
            eprintln!("cinch watch: {e}");
            return 1;
        }
    };

    let mut clock = watcher.clock();
    let stats = watcher.stats();
    if args.as_json {
        println!(
            "{}",
            serde_json::json!({
                "event": "ready",
                "mode": args.sub,
                "entry": entry.display().to_string(),
                "root": stats.root,
                "backend": stats.backend,
                "clock": clock,
                "watched_dirs": stats.watched_dirs,
                "indexed_files": stats.indexed_files,
            })
        );
    } else {
        eprintln!(
            "cinch watch {}: watching `{}` ({}, {} dirs, {} files, clock={})",
            args.sub, stats.root, stats.backend, stats.watched_dirs, stats.indexed_files, clock
        );
    }

    let mut running_child: Option<Child> = None;
    let mut cycle = 0usize;

    let run_once = |cycle_idx: usize,
                    trigger_files: &[String],
                    current_clock: &str,
                    child_slot: &mut Option<Child>|
     -> i32 {
        if args.clear && !args.as_json {
            print!("\x1b[2J\x1b[H");
            let _ = std::io::stdout().flush();
        }
        let started = Instant::now();
        let build_out = match kind {
            CompileKind::Check => None,
            CompileKind::Build => args.out.clone(),
            CompileKind::Run => Some(
                args.out.clone().unwrap_or_else(|| {
                    std::env::temp_dir().join(format!("cinch_watch_run_{}", std::process::id()))
                }),
            ),
        };
        let opts = DriverOptions {
            opt_level: args.opt_level,
            shared: args.shared && matches!(kind, CompileKind::Build),
            native_objects: args.native_objects.clone(),
            ..DriverOptions::default()
        };
        let mode = match kind {
            CompileKind::Check => Mode::Check,
            CompileKind::Build | CompileKind::Run => Mode::Build,
        };
        let (code, err_msg) = match driver_opts(mode, &entry, build_out.as_deref(), &opts) {
            Ok(c) => (c, None),
            Err(e) => {
                let msg = e.to_string();
                if !args.as_json {
                    eprintln!("cinch: {msg}");
                }
                (1, Some(msg))
            }
        };
        let elapsed_ms = started.elapsed().as_millis() as u64;

        if matches!(kind, CompileKind::Run) {
            if let Some(mut prev) = child_slot.take() {
                let _ = prev.kill();
                let _ = prev.wait();
            }
            if code == 0 {
                if let Some(bin) = &build_out {
                    match Command::new(bin).args(&args.prog_args).spawn() {
                        Ok(ch) => *child_slot = Some(ch),
                        Err(e) => eprintln!("cinch watch run: failed to launch `{}`: {e}", bin.display()),
                    }
                }
            }
        }

        if args.as_json {
            println!(
                "{}",
                serde_json::json!({
                    "event": "reload",
                    "cycle": cycle_idx,
                    "status": if code == 0 { "ok" } else { "error" },
                    "exit_code": code,
                    "elapsed_ms": elapsed_ms,
                    "clock": current_clock,
                    "changed": trigger_files,
                    "error": err_msg,
                })
            );
            let _ = std::io::stdout().flush();
        } else {
            let tag = if code == 0 { "OK" } else { "FAIL" };
            let why = if trigger_files.is_empty() {
                "initial".to_string()
            } else {
                trigger_files.join(", ")
            };
            eprintln!(
                "[cycle {cycle_idx}] {tag} ({elapsed_ms} ms) clock={current_clock} changed=[{why}]"
            );
        }
        code
    };

    // Initial compile cycle.
    cycle += 1;
    let mut last_code = run_once(cycle, &[], &clock, &mut running_child);

    loop {
        if let Some(max) = args.max_cycles {
            if cycle >= max {
                break;
            }
        }
        match watcher.wait_since(&clock, &expr, args.timeout_ms) {
            Ok(Some(batch)) => {
                clock = batch.clock;
                let changed: Vec<String> = batch
                    .events
                    .into_iter()
                    .map(|e| format!("{}({})", e.rel_path, e.kind.as_str()))
                    .collect();
                cycle += 1;
                last_code = run_once(cycle, &changed, &clock, &mut running_child);
            }
            Ok(None) => break,
            Err(e) => {
                eprintln!("cinch watch: watcher error: {e}");
                last_code = 1;
                break;
            }
        }
    }

    if let Some(mut prev) = running_child.take() {
        let _ = prev.kill();
        let _ = prev.wait();
    }
    if args.max_cycles.is_some() || args.timeout_ms.is_some() {
        last_code
    } else {
        0
    }
}

/// Drive the self-hosted compiler's resident incremental `--serve-stream`
/// server directly from Watchman kernel notifications.
fn run_watch_serve(args: WatchCliArgs) -> i32 {
    let Some(entry) = args.target.clone() else {
        eprintln!("cinch watch serve: missing <file.cinch>");
        return 2;
    };
    let Some(stage_dir) = args.stage_dir.clone() else {
        eprintln!("cinch watch serve: missing --stage <stage-dir> (e.g. build/bootstrap/stage3)");
        return 2;
    };
    let compiler = stage_dir.join("cinch");
    if !compiler.is_file() {
        eprintln!(
            "cinch watch serve: staged compiler not found at `{}`",
            compiler.display()
        );
        return 1;
    }
    let interfaces = args
        .interfaces
        .clone()
        .unwrap_or_else(|| stage_dir.join("base-interfaces.json"));
    let objects = args
        .objects
        .clone()
        .unwrap_or_else(|| stage_dir.join("objects.json"));
    let ir_out = args.out.clone().unwrap_or_else(|| {
        std::env::temp_dir().join(format!("cinch_watch_serve_{}.ll", std::process::id()))
    });

    let root = resolve_watch_root(&args, &entry);
    let watcher = match start_watcher(&root, build_watch_config(&args)) {
        Ok(w) => w,
        Err(e) => {
            eprintln!("cinch watch serve: {e}");
            return 1;
        }
    };
    let expr = build_filter_expr(&args, true);
    let mut clock = watcher.clock();

    let mut child = match Command::new(&compiler)
        .arg("--serve-stream")
        .arg("--interfaces")
        .arg(&interfaces)
        .arg("--objects")
        .arg(&objects)
        .arg(&entry)
        .arg(&ir_out)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
    {
        Ok(c) => c,
        Err(e) => {
            eprintln!("cinch watch serve: failed to spawn `{}`: {e}", compiler.display());
            return 1;
        }
    };

    let mut child_in = child.stdin.take().expect("piped stdin");
    let mut child_out = BufReader::new(child.stdout.take().expect("piped stdout"));

    // Wait for resident server readiness line.
    let mut line = String::new();
    match child_out.read_line(&mut line) {
        Ok(n) if n > 0 => {
            if args.as_json {
                print!("{line}");
            } else {
                eprintln!(
                    "cinch watch serve: resident compiler ready ({}, clock={clock})",
                    watcher.backend_name()
                );
            }
        }
        _ => {
            eprintln!("cinch watch serve: resident compiler exited before ready");
            let _ = child.wait();
            return 1;
        }
    }

    let mut cycle = 0usize;
    let trigger_rebuild = |cin: &mut std::process::ChildStdin,
                           cout: &mut BufReader<std::process::ChildStdout>,
                           cycle_idx: usize,
                           cur_clock: &str,
                           changed: &[String]|
     -> Result<bool, String> {
        if changed.is_empty() {
            writeln!(cin, "rebuild").map_err(|e| format!("write to server failed: {e}"))?;
        } else {
            writeln!(cin, "changed {} {}", cur_clock, changed.join(","))
                .map_err(|e| format!("write to server failed: {e}"))?;
        }
        cin.flush().map_err(|e| format!("flush failed: {e}"))?;
        loop {
            let mut ev_line = String::new();
            let n = cout
                .read_line(&mut ev_line)
                .map_err(|e| format!("read from server failed: {e}"))?;
            if n == 0 {
                return Err("resident compiler closed stdout unexpectedly".to_string());
            }
            if args.as_json {
                print!("{ev_line}");
                let _ = std::io::stdout().flush();
            } else if ev_line.contains("\"event\":\"done\"")
                || ev_line.contains("\"event\":\"error\"")
            {
                let trimmed = ev_line.trim();
                let why = if changed.is_empty() {
                    "initial".to_string()
                } else {
                    changed.join(", ")
                };
                eprintln!("[serve cycle {cycle_idx}] clock={cur_clock} changed=[{why}] -> {trimmed}");
            }
            if ev_line.contains("\"event\":\"done\"") {
                return Ok(true);
            }
            if ev_line.contains("\"event\":\"error\"") {
                return Ok(false);
            }
        }
    };

    // Initial incremental compile.
    cycle += 1;
    let _ = trigger_rebuild(&mut child_in, &mut child_out, cycle, &clock, &[]);

    loop {
        if let Some(max) = args.max_cycles {
            if cycle >= max {
                break;
            }
        }
        match watcher.wait_since(&clock, &expr, args.timeout_ms) {
            Ok(Some(batch)) => {
                clock = batch.clock;
                let changed: Vec<String> = batch.events.into_iter().map(|e| e.rel_path).collect();
                cycle += 1;
                if let Err(e) = trigger_rebuild(&mut child_in, &mut child_out, cycle, &clock, &changed)
                {
                    eprintln!("cinch watch serve: {e}");
                    break;
                }
            }
            Ok(None) => break,
            Err(e) => {
                eprintln!("cinch watch serve: watcher error: {e}");
                break;
            }
        }
    }

    let _ = writeln!(child_in, "quit");
    let _ = child_in.flush();
    drop(child_in);
    let _ = child.wait();
    0
}

fn run_watch_query(args: WatchCliArgs) -> i32 {
    let root = args.target.clone().unwrap_or_else(|| PathBuf::from("."));
    let watcher = match start_watcher(&root, build_watch_config(&args)) {
        Ok(w) => w,
        Err(e) => {
            eprintln!("cinch watch query: {e}");
            return 1;
        }
    };
    let expr = build_filter_expr(&args, false);

    if let Some(sync_ms) = args.sync_ms {
        if let Err(e) = watcher.sync(sync_ms) {
            eprintln!("cinch watch query: sync failed: {e}");
            return 1;
        }
    }

    if !args.wait_stream {
        let qr = watcher.query_since(&args.since, &expr);
        if args.as_json {
            println!("{}", qr.to_json());
        } else {
            let stats = watcher.stats();
            println!(
                "root: {} (backend={}, watched_dirs={})",
                stats.root, stats.backend, stats.watched_dirs
            );
            println!(
                "clock: {} (fresh={})",
                qr.clock, qr.is_fresh_instance
            );
            println!("matches ({}):", qr.events.len());
            for ev in &qr.events {
                println!(
                    "  [{}] {} ({} bytes, hash={:016x}, oclock={})",
                    ev.kind.as_str(),
                    ev.rel_path,
                    ev.size,
                    ev.content_hash,
                    ev.oclock
                );
            }
        }
        return 0;
    }

    // Streaming Watchman subscription mode (`--wait`).
    let mut clock = if args.since.is_empty() {
        watcher.clock()
    } else {
        args.since.clone()
    };
    if args.as_json {
        println!("{}", watcher.stats().to_json());
        let _ = std::io::stdout().flush();
    } else {
        eprintln!(
            "watching `{}` ({}, clock={clock})",
            watcher.root().display(),
            watcher.backend_name()
        );
    }

    let mut delivered = 0usize;
    loop {
        if let Some(max) = args.max_cycles {
            if delivered >= max {
                break;
            }
        }
        match watcher.wait_since(&clock, &expr, args.timeout_ms) {
            Ok(Some(batch)) => {
                clock = batch.clock.clone();
                delivered += 1;
                if args.as_json {
                    println!("{}", batch.to_json());
                    let _ = std::io::stdout().flush();
                } else {
                    for ev in &batch.events {
                        println!(
                            "[{}] {} ({})",
                            clock,
                            ev.rel_path,
                            ev.kind.as_str()
                        );
                    }
                }
            }
            Ok(None) => break,
            Err(e) => {
                eprintln!("cinch watch query: {e}");
                return 1;
            }
        }
    }
    0
}

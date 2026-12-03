# Chapter 32: File Watching & Reload-on-Save

Cinch includes a zero-dependency, **Watchman-class** file watching subsystem spanning the runtime (`cinchruntime`), the standard library (`Effect.Watch`), the compiler CLI (`cinch watch`, `cinch hotpatch watch`), and the self-hosted compiler's resident incremental server (`--serve-stream`).

## Architecture & Guarantees

Rather than fragile mtime polling or raw OS callbacks that drop events under load, Cinch's watcher implements the core invariants popularized by Facebook's Watchman:

| Guarantee | Mechanism |
| --- | --- |
| **Zero-polling kernel delivery** | Raw Linux `inotify_init1` + `ppoll` (`x86_64`, `aarch64`, `x86`) and macOS `kqueue` `EVFILT_VNODE` (`O_EVTONLY`), with a portable recrawl fallback on WASI/unsupported targets. |
| **Monotonic logical clocks** | Every settled change batch advances a per-root clock `c:<instance>:<tick>`. Consumers issue `since` queries and never miss events that occur while a build is in flight. |
| **Overflow & restart recovery** | If the kernel queue overflows (`IN_Q_OVERFLOW`) or a clock comes from a previous process, the watcher performs a full recrawl diff and marks `is_fresh_instance = true` so callers receive an exact, complete view. |
| **Cookie synchronization barriers** | `watch-sync` / `--sync-ms` creates and unlinks a hidden `.cinch-watch-cookie-<pid>-<seq>` file in the watched root and blocks until the kernel notification stream delivers that cookie — proving all prior filesystem writes are indexed. |
| **Settle debouncing** | Rapid multi-step editor saves (`write tmp -> fsync -> rename -> unlink`) and `git checkout` bursts coalesce within `settle_ms` (default 30 ms, capped at `max_settle_ms` = 500 ms) into a single atomic change batch. |
| **Content-hash deduplication** | Files up to 4 MiB are fingerprinted with FNV-1a; re-saving identical bytes (`:w`, `touch`) does not trigger spurious recompiles (configurable via `--no-content-dedup`). |
| **Nested directory race immunity** | Newly created or renamed directories are registered with the kernel watcher *before* being crawled, so files written immediately inside `mkdir -p a/b/c` are never missed. |
| **VCS deferral (`state-enter` / `state-leave`)** | Entering a named state (e.g., `"git.rebase"`, `"cinch.bundle"`) pauses `watch-wait` subscriber delivery until the matching `state-leave`, flushing one coalesced batch afterward. |
| **Project config & ignores** | Automatically respects `.watchmanconfig` (`ignore_dirs`, `settle`), `.cinchwatchignore` (line-based globs/dirs), and built-in VCS/editor ignores (`.git`, `.jj`, `target`, `node_modules`, `*.swp`, `*~`, `.#*`). |

## Compiler Reload-on-Save (`cinch watch`)

```sh
# Instant typechecking on save:
cinch watch check src/Main.cinch

# Rebuild a native executable (or --shared library) on save:
cinch watch build src/Main.cinch -o build/app --opt-level 1

# Compile, run, and cleanly restart a long-running process on save:
cinch watch run src/Server.cinch -- --port 8080

# Drive the self-hosted compiler's resident incremental `--serve-stream` server
# (keeps decoded contracts, item fingerprints, and unit IR cache resident in RAM):
cinch watch serve src/Main.cinch --stage build/bootstrap/stage3 -o build/Main.ll

# Watchman-style delta queries & JSONL streaming:
cinch watch query . --suffix cinch --sync-ms 1000 --json
cinch watch query . --suffix cinch --wait --json
```

`cinch hotpatch watch` also runs directly on this kernel watcher, verifying upgrades, rebuilding versioned `.so`/`.dylib` bundles, and atomically publishing `.hotpatch.json` manifests within milliseconds of saving.

## Self-Hosted Resident Protocol (`--serve-stream`)

The self-hosted compiler's `--serve-stream` mode (`compiler/Cinch.Pipeline.cinch`) accepts Watchman trigger lines directly:

- `changed <clock> <file1,file2,...>` — emits `{"event":"watch","revision":N,"trigger":"..."}`, short-circuits byte-identical saves to a sub-millisecond `noop` `done` event, and otherwise runs incremental `PlanBodyOnly` / `PlanFullRebuild` compilation.

## Standard Library API (`Effect.Watch`)

Cinch programs can embed the exact same Watchman engine natively via `Effect.Watch`:

```cinch
import Effect.Watch

-- Open a kernel watcher, read its initial clock, sync via cookie, and wait for settled edits:
case watch-open "." default-watch-config of
  Err err -> ...
  Ok root ->
    case watch-clock root of
      Ok c0 ->
        case watch-wait root c0 (watch-filter-suffix "cinch") 5000 of
          Ok (Some batch) -> ... -- batch clock, is-fresh, JSON events
          Ok None -> ...         -- idle timeout
          Err err -> ...
      Err err -> ...
```

Key exports of `Effect.Watch`:

- `watch-open`, `watch-open-default`, `watch-close`
- `watch-clock`, `watch-sync`, `watch-recrawl`
- `watch-query-since`, `watch-wait`
- `watch-state-enter`, `watch-state-leave`
- `watch-stats-json`
- Filter builders: `watch-filter-all`, `watch-filter-suffix`, `watch-filter-glob`, `watch-filter-dir` (or structured JSON filters `{"suffix":["cinch"],"glob":"src/**/*.cinch","files_only":true,"exclude":["**/gen/**"]}`).

See [`examples/watch/WatchDemo.cinch`](../examples/watch/WatchDemo.cinch) for a complete runnable program.

# Watchman-Class File Watching & Reload-on-Save Examples

Cinch ships a zero-dependency, Watchman-inspired file watching engine across
`cinchruntime` (`Effect.Watch`), the `cinch` CLI (`cinch watch`, `cinch hotpatch watch`),
and the self-hosted compiler's resident incremental server (`--serve-stream`).

## Running the Cinch `Effect.Watch` Demo

```sh
cd examples/watch
cinch run WatchDemo.cinch
rm -f .demo_scratch.cinch
```

## Using `cinch watch` for Compiler Reload-on-Save

```sh
# 1. Type-check automatically on every file save (inotify / kqueue + 30ms settle):
cinch watch check src/Main.cinch

# 2. Rebuild a native binary on every save:
cinch watch build src/Main.cinch -o build/app --opt-level 1

# 3. Compile, run, and cleanly restart on every save:
cinch watch run src/Server.cinch -- --port 8080

# 4. Drive the self-hosted compiler's resident incremental --serve-stream server:
cinch watch serve src/Main.cinch --stage build/bootstrap/stage3 -o build/Main.ll

# 5. Watchman-style delta queries & JSONL streaming:
cinch watch query . --suffix cinch --sync-ms 1000 --json
cinch watch query . --suffix cinch --wait --json
```

## Project Configuration

Place a `.watchmanconfig` or `.cinchwatchignore` in your project root:

```json
{
  "ignore_dirs": ["build", "dist", "generated"],
  "settle": 30
}
```

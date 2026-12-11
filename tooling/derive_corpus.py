#!/usr/bin/env python3
"""Compare what `deriving` produces under two compilers.

Every program in the repository that derives an instance (`deriving (...)`
or `#[derive(...)]`) is checked twice, once by a baseline compiler with
its base library and once by a candidate with its own, and the derived
code is compared:

- interface rows: the instance exports of every module's `.cpk`
  interface, keyed by class and head (`cinch meta diff`, instance lines);
- Core: the entry module's `elaborated` and `lowered` Core dumps
  (`cinch core emit`), with join labels renumbered and the tick count
  dropped, since both vary with unrelated compiler state.

The corpus is the deriving modules of `seed/prelude`, `packages/*` and
`examples/`, every Cinch program embedded in a `seed/tests/*.rs` string
literal, the `cinch` fences of `learn/` and `reference/`, and the
fixtures in `tooling/derive-corpus/`. The base library itself is compared
through its interface package (`cinch base-artifact`).

The baseline is the compiler and base library from before a deriver moved
from Rust to a `meta rule`; for the retirement of `seed/src/derive.rs`,
build `seed/` at the commit before the migration and copy its
`target/debug/cinch` and `prelude/` aside:

    tooling/derive_corpus.py \\
      --baseline-compiler /tmp/derive-baseline/cinch \\
      --baseline-base /tmp/derive-baseline/prelude \\
      --compiler seed/target/debug/cinch --base seed/prelude

A program neither side checks is listed as skipped (a multi-module test
fixture, a `format!` template); one only one side checks is a difference.
The exit code is 0 when nothing differs.
"""

import argparse
import concurrent.futures
import difflib
import os
import re
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
DERIVES = re.compile(r"deriving\b|#\[derive\(")
COMMENT = re.compile(r"--.*")


def derives(src):
    """Whether Cinch source `src` has a deriving clause outside comments."""
    return bool(DERIVES.search(COMMENT.sub("", src)))


def deriving_files(top):
    """The `.cinch` files under `top` that derive an instance."""
    if not top.is_dir():
        return []
    return sorted(
        p for p in top.rglob("*.cinch")
        if "build" not in p.parts and derives(p.read_text(errors="replace"))
    )


def unescape_rust(body):
    """The text of a non-raw Rust string literal's body."""
    out = []
    i = 0
    while i < len(body):
        c = body[i]
        if c != "\\":
            out.append(c)
            i += 1
            continue
        nxt = body[i + 1] if i + 1 < len(body) else ""
        if nxt == "\n":
            i += 2
            while i < len(body) and body[i] in " \t\n":
                i += 1
            continue
        out.append({"n": "\n", "t": "\t", "r": "\r", "0": "\0", '"': '"', "\\": "\\", "'": "'"}.get(nxt, nxt))
        i += 2
    return "".join(out)


RAW_STRING = re.compile(r'r(#+)"(.*?)"\1', re.S)
PLAIN_STRING = re.compile(r'"((?:[^"\\]|\\.)*)"', re.S)


def rust_fixtures():
    """Every deriving Cinch program embedded in a `seed/tests` string."""
    seen = set()
    for test in sorted((ROOT / "seed/tests").glob("*.rs")):
        text = test.read_text(errors="replace")
        bodies = [m.group(2) for m in RAW_STRING.finditer(text)]
        bodies += [unescape_rust(m.group(1)) for m in PLAIN_STRING.finditer(RAW_STRING.sub("", text))]
        for n, src in enumerate(b for b in bodies if derives(b) and "\n" in b):
            if src in seen:
                continue
            seen.add(src)
            yield f"test-{test.stem}-{n}", src


FENCE = re.compile(r"```cinch[^\n]*\n(.*?)```", re.S)


def doc_fixtures():
    """Every deriving `cinch` fence of the learn and reference chapters."""
    for top in ("learn", "reference"):
        for doc in sorted((ROOT / top).rglob("*.md")):
            for n, m in enumerate(FENCE.finditer(doc.read_text(errors="replace"))):
                if derives(m.group(1)):
                    yield f"doc-{doc.stem}-{n}", m.group(1)


def curated_fixtures():
    for path in sorted((ROOT / "tooling/derive-corpus").glob("*.cinch")):
        yield f"fixture-{path.stem}", path.read_text()


class Side:
    """One compiler with a private copy of its base library and the
    corpus's packages, so build directories never land in the tree."""

    def __init__(self, name, compiler, base, work):
        self.name = name
        self.compiler = str(Path(compiler).resolve())
        self.root = work / name
        self.base = self.root / "prelude"
        shutil.copytree(base, self.base, ignore=shutil.ignore_patterns("build"))
        self.env = dict(os.environ, CINCH_BASE=str(self.base), CINCH_STDLIB=str(self.base))
        self.env.pop("CARGO_TARGET_DIR", None)

    def run(self, args, cwd, timeout):
        try:
            p = subprocess.run([self.compiler, *args], cwd=cwd, env=self.env, capture_output=True, text=True, timeout=timeout)
            return p.returncode, p.stdout + p.stderr
        except subprocess.TimeoutExpired:
            return 124, f"timed out after {timeout}s"


JOIN = re.compile(r"\bj(\d+)\b")


def normalize_core(text):
    """Core with what unrelated compiler state changes removed: the tick
    count, and join labels, renumbered per unit by first appearance."""
    out = []
    labels = {}
    for line in text.splitlines():
        if line.startswith("@ticks"):
            continue
        if line.startswith("unit "):
            labels = {}
        out.append(JOIN.sub(lambda m: "j" + str(labels.setdefault(m.group(1), len(labels))), line))
    return out


def check(side, item, timeout):
    """Emit both Core stages for one corpus item; the outcome and the
    paths of what it wrote."""
    cwd, entry = item["locate"](side)
    stem = Path(entry).stem
    dumps = {}
    for stage in ("elaborated", "lowered"):
        out = Path(cwd) / f"{stem}.{stage}.core"
        code, log = side.run(["core", "emit", entry, f"--stage={stage}", "-o", str(out)], cwd, timeout)
        if code != 0:
            return {"ok": False, "log": log.strip()}
        dumps[stage] = out.read_text()
    cpk = (Path(cwd) / Path(entry).parent / "build" / f"{stem}.cpk")
    kept = side.root / "cpk" / f"{item['name']}.cpk"
    kept.parent.mkdir(exist_ok=True)
    shutil.copyfile(cpk, kept)
    return {"ok": True, "core": dumps, "cpk": kept}


def instance_lines(candidate, old_cpk, new_cpk, cwd):
    code, out = candidate.run(["meta", "diff", str(old_cpk), str(new_cpk)], cwd, 600)
    if code != 0:
        return [f"meta diff failed: {out.strip()}"]
    return [line for line in out.splitlines() if ": instance " in line]


def compare(item, base, cand, candidate, work):
    if not base["ok"] and not cand["ok"]:
        return "skipped", []
    if base["ok"] != cand["ok"]:
        failed = "baseline" if not base["ok"] else "candidate"
        log = (base if not base["ok"] else cand)["log"]
        return "differs", [f"only the {failed} fails: {log[:2000]}"]
    lines = instance_lines(candidate, base["cpk"], cand["cpk"], work)
    for stage in ("elaborated", "lowered"):
        a, b = normalize_core(base["core"][stage]), normalize_core(cand["core"][stage])
        if a != b:
            diff = list(difflib.unified_diff(a, b, f"baseline {stage}", f"candidate {stage}", lineterm="", n=2))
            lines.append(f"{stage} Core differs:")
            lines.extend(diff[:200])
            if len(diff) > 200:
                lines.append(f"... {len(diff) - 200} more diff lines")
    return ("differs" if lines else "identical"), lines


def corpus():
    items = []
    for path in deriving_files(ROOT / "seed/prelude"):
        rel = path.relative_to(ROOT / "seed/prelude")
        items.append({"name": f"base-{str(rel).replace('/', '-')}",
                      "locate": lambda side, rel=rel: (str((side.base / rel).parent), (side.base / rel).name)})
    for top in ("packages", "examples"):
        for path in deriving_files(ROOT / top):
            pkg = next((p for p in path.parents if (p / "package.toml").exists()), path.parent)
            rel = path.relative_to(pkg)
            pkg_rel = pkg.relative_to(ROOT)

            def locate(side, pkg=pkg, pkg_rel=pkg_rel, rel=rel):
                copy = side.root / pkg_rel
                if not copy.exists():
                    shutil.copytree(pkg, copy, ignore=shutil.ignore_patterns("build", "target", "node_modules"))
                return str(copy), str(rel)

            items.append({"name": f"{top}-{str(pkg_rel / rel).replace('/', '-')}", "locate": locate})
    for name, src in [*rust_fixtures(), *doc_fixtures(), *curated_fixtures()]:
        def locate(side, name=name, src=src):
            d = side.root / "fixtures" / name
            d.mkdir(parents=True, exist_ok=True)
            (d / "Main.cinch").write_text(src)
            return str(d), "Main.cinch"

        items.append({"name": name, "locate": locate})
    return items


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--baseline-compiler", required=True)
    ap.add_argument("--baseline-base", required=True)
    ap.add_argument("--compiler", required=True)
    ap.add_argument("--base", required=True)
    ap.add_argument("--jobs", type=int, default=4)
    ap.add_argument("--match", default="", help="only corpus items whose name contains this text")
    ap.add_argument("--timeout", type=int, default=900)
    ap.add_argument("--no-base-artifact", action="store_true", help="skip the base library's interface package")
    ap.add_argument("--keep", action="store_true", help="keep the work directory")
    args = ap.parse_args()

    work = Path(tempfile.mkdtemp(prefix="derive-corpus-"))
    baseline = Side("baseline", args.baseline_compiler, args.baseline_base, work)
    candidate = Side("candidate", args.compiler, args.base, work)
    items = [i for i in corpus() if args.match in i["name"]]
    # Copy each package once per side before the workers race to it.
    for item in items:
        item["locate"](baseline)
        item["locate"](candidate)

    results = {}
    with concurrent.futures.ThreadPoolExecutor(max_workers=args.jobs) as pool:
        futures = {}
        for item in items:
            for side in (baseline, candidate):
                futures[pool.submit(check, side, item, args.timeout)] = (item["name"], side.name)
        for fut in concurrent.futures.as_completed(futures):
            results[futures[fut]] = fut.result()

    counts = {"identical": 0, "differs": 0, "skipped": 0}
    report = []
    for item in items:
        verdict, lines = compare(item, results[(item["name"], "baseline")], results[(item["name"], "candidate")], candidate, work)
        counts[verdict] += 1
        if verdict == "skipped":
            report.append(f"skipped   {item['name']}")
        elif verdict == "identical":
            report.append(f"identical {item['name']}")
        else:
            report.append(f"DIFFERS   {item['name']}")
            report.extend("    " + line for line in lines)

    if not args.no_base_artifact:
        cpks = {}
        for side in (baseline, candidate):
            out = side.root / "base-artifact"
            code, log = side.run(["base-artifact", "--out", str(out)], side.root, 3600)
            found = list(out.rglob("package.cpk")) if code == 0 else []
            cpks[side.name] = found[0] if found else None
            if not found:
                report.append(f"DIFFERS   base-artifact: {side.name} failed: {log.strip()[:2000]}")
        if all(cpks.values()):
            lines = instance_lines(candidate, cpks["baseline"], cpks["candidate"], work)
            verdict = "differs" if lines else "identical"
            counts[verdict] += 1
            report.append(("DIFFERS   " if lines else "identical ") + "base-artifact")
            report.extend("    " + line for line in lines)
        else:
            counts["differs"] += 1

    print("\n".join(report))
    print(f"\n{counts['identical']} identical, {counts['differs']} differ, {counts['skipped']} skipped")
    if args.keep:
        print(f"work directory: {work}")
    else:
        shutil.rmtree(work, ignore_errors=True)
    sys.exit(1 if counts["differs"] else 0)


if __name__ == "__main__":
    main()

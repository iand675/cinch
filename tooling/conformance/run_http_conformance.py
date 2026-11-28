#!/usr/bin/env python3
"""Wave 7 Protocol Conformance, Fuzzing, Chaos & Interop Orchestrator.

Runs and aggregates all 19 protocol conformance, security corpus, deterministic
chaos, formal model, and multi-protocol interop suites across the Cinch
High-Throughput Engine:

  1.  HTTP/1.1 RFC 9112 Smuggling & Fuzzing        (`net_http_v1`)
  2.  HPACK RFC 7541 Appendix C                    (`net_http_hpack`)
  3.  QPACK RFC 9204 Appendix A/B                  (`net_http_qpack`)
  4.  HTTP/2 RFC 9113 & CVE-2023-44487 Rapid-Reset (`net_http_v2`)
  5.  QUIC Crypto & Framing RFC 9000/9001          (`net_quic_crypto`)
  6.  QUIC Loss Recovery & CC RFC 9002             (`net_quic_recovery`)
  7.  QUIC Connection & NAT Migration Chaos        (`net_quic_conn`)
  8.  HTTP/3 RFC 9114 & RFC 9297 H3 Datagrams      (`net_http_v3`)
  9.  WebSockets RFC 6455/8441 Autobahn Rules      (`net_http_ws`)
  10. Static Path Traversal Security & sendfile    (`net_http_static`)
  11. gRPC over HTTP/2 (All 4 RPC Modes)           (`net_http_grpc`)
  12. Unified Single-Port Multi-Protocol Server    (`net_http_unified`)
  13. Storage WAL Torn-Sector Chaos & M10          (`store_wal`)
  14. KV RESP2/RESP3 DoS Corpus & Hegel Fuzzing    (`store_kv_resp`)
  15. KV Engine Multi-Core Linearizability & M11   (`store_kv_engine`)
  16. LSM Storage Crash & Compaction Chaos         (`store_lsm_engine`)
  17. Distributed Log Broker & sendfile            (`stream_log`)
  18. Aeron Reliable UDP 5%-Loss Chaos             (`net_aeron`)
  19. Viewstamped Replication 10M-Tick Chaos & M12 (`consensus_vsr`)

Also probes external interop tool availability (`curl`, `h2spec`, `h2load`,
`wrk`, `redis-benchmark`) and, when `curl` is installed, compiles and runs a
short-lived live `Net.Http.Server` loopback probe under
`CINCH_RC_DEBUG=1 CINCH_LEAK_CHECK=1`, verifying live `curl --http1.1` (and
`curl --http2-prior-knowledge` when curl supports HTTP/2) end-to-end with
`leaked=0`.
"""

from __future__ import annotations

import argparse
import dataclasses
import datetime
import json
import os
import platform
import re
import resource
import shutil
import subprocess
import sys
import tempfile
import time
from pathlib import Path
from typing import Any

HERE = Path(__file__).resolve().parent
REPO_ROOT = HERE.parents[1]


@dataclasses.dataclass(frozen=True)
class SuiteSpec:
    index: int
    domain: str
    target: str
    rfc_scope: str
    vectors_and_chaos: str


SUITES: tuple[SuiteSpec, ...] = (
    SuiteSpec(
        index=1,
        domain="HTTP/1.1 Smuggling & Fuzzing",
        target="net_http_v1",
        rfc_scope="RFC 9112, M5 Http1Machine",
        vectors_and_chaos="35 attack vectors, 1,000-trial Hegel fuzz, loopback pipelining, 50k zero-alloc",
    ),
    SuiteSpec(
        index=2,
        domain="HPACK Header Compression",
        target="net_http_hpack",
        rfc_scope="RFC 7541 Appendix A/B/C",
        vectors_and_chaos="C.1-C.6 exact wire vectors, 256B Huffman, DoS/padding rejection, 50k zero-alloc",
    ),
    SuiteSpec(
        index=3,
        domain="QPACK Header Compression",
        target="net_http_qpack",
        rfc_scope="RFC 9204 Appendix A/B",
        vectors_and_chaos="99 static entries, B.1-B.5 wire vectors, attack rejection, 50k zero-alloc",
    ),
    SuiteSpec(
        index=4,
        domain="HTTP/2 & Rapid-Reset Defense",
        target="net_http_v2",
        rfc_scope="RFC 9113, RFC 9218, CVE-2023-44487, M7",
        vectors_and_chaos="Preface, CONTINUATION lock, ENHANCE_YOUR_CALM, 1,000-trial Hegel torture, 25k zero-alloc",
    ),
    SuiteSpec(
        index=5,
        domain="QUIC Crypto & Wire Framing",
        target="net_quic_crypto",
        rfc_scope="RFC 9000, RFC 9001 Appendix A",
        vectors_and_chaos="A.2-A.5 bit-for-bit vectors, varint boundaries, all frames, 50k 1-RTT zero-alloc",
    ),
    SuiteSpec(
        index=6,
        domain="QUIC Recovery, BBRv2 & CUBIC",
        target="net_quic_recovery",
        rfc_scope="RFC 9002",
        vectors_and_chaos="ACK map, PTO backoff, 10 Gbps / 20 ms BBRv2 + CUBIC + pacer, 50k zero-alloc",
    ),
    SuiteSpec(
        index=7,
        domain="QUIC Connection & Migration Chaos",
        target="net_quic_conn",
        rfc_scope="RFC 9000 §9, RFC 9221, M8 QuicMachine",
        vectors_and_chaos="Retry/0-RTT/KeyUpdate/DATAGRAM/GSO, 1,000-seed 5%-loss + NAT migration chaos, 20k zero-alloc",
    ),
    SuiteSpec(
        index=8,
        domain="HTTP/3 & RFC 9297 Datagrams",
        target="net_http_v3",
        rfc_scope="RFC 9114, RFC 9218, RFC 9297, M9",
        vectors_and_chaos="Critical streams, SETTINGS-first, forbidden H2 rejection, GREASE, e2e QUIC H3, 25k zero-alloc",
    ),
    SuiteSpec(
        index=9,
        domain="WebSockets & Autobahn Corpus",
        target="net_http_ws",
        rfc_scope="RFC 6455, RFC 8441, Autobahn",
        vectors_and_chaos="Handshake vector, UTF-8 1007 & protocol 1002 corpus, 4-core SPSC fanout, 50k zero-alloc",
    ),
    SuiteSpec(
        index=10,
        domain="Static Traversal & sendfile",
        target="net_http_static",
        rfc_scope="RFC 9110 Range/ETag, sendfile(2)",
        vectors_and_chaos="29 traversal vectors, MIME, .zst/.br/.gz, 304/206/416, 256 KiB sendfile, 25k zero-alloc",
    ),
    SuiteSpec(
        index=11,
        domain="gRPC over HTTP/2 (4 Modes)",
        target="net_http_grpc",
        rfc_scope="gRPC HTTP/2 Spec",
        vectors_and_chaos="5B framing, 6 timeout units, Unary/Server/Client/Bidi + Trailers-Only, 50k zero-alloc",
    ),
    SuiteSpec(
        index=12,
        domain="Unified Single-Port Server",
        target="net_http_unified",
        rfc_scope="H1+H2+H3+WS+Static+gRPC+Compat",
        vectors_and_chaos="Single-port multi-protocol loopback, http-world-record example, 25k zero-alloc",
    ),
    SuiteSpec(
        index=13,
        domain="Storage WAL Chaos",
        target="store_wal",
        rfc_scope="M10 WalMachine, F_NOCACHE",
        vectors_and_chaos="10,000-seed power-loss & 512B torn-sector chaos, live recovery, 50k zero-alloc",
    ),
    SuiteSpec(
        index=14,
        domain="KV RESP2/RESP3 Security & Fuzz",
        target="store_kv_resp",
        rfc_scope="RESP2 / RESP3",
        vectors_and_chaos="36 DoS attack vectors, 1,000-trial Hegel differential fuzz, 100k pipelined zero-alloc",
    ),
    SuiteSpec(
        index=15,
        domain="KV Multi-Core Linearizability",
        target="store_kv_engine",
        rfc_scope="M11 KvMeshMachine",
        vectors_and_chaos="SwissTable + TTL + WAL, pinned-core linearizability, loopback RESP, 100k zero-alloc",
    ),
    SuiteSpec(
        index=16,
        domain="LSM Crash & Compaction Chaos",
        target="store_lsm_engine",
        rfc_scope="LSM L0-L2, Bloom, S3-FIFO, CRC32C",
        vectors_and_chaos="5,000-seed crash + torn-WAL + compaction chaos vs linear model, 50k zero-alloc",
    ),
    SuiteSpec(
        index=17,
        domain="Stream Log Broker & sendfile",
        target="stream_log",
        rfc_scope="Partitioned Log, sendfile(2)",
        vectors_and_chaos="Group-commit, sparse index, torn-tail recovery, multi-core sendfile broker, 50k zero-alloc",
    ),
    SuiteSpec(
        index=18,
        domain="Aeron Reliable UDP Chaos",
        target="net_aeron",
        rfc_scope="Aeron DATA/SM/NAK/SETUP, CRC32C",
        vectors_and_chaos="2,000-msg 5%-loss / 10%-reorder / 5%-dup UDP sim, Disruptor IPC, live UDP, 50k zero-alloc",
    ),
    SuiteSpec(
        index=19,
        domain="Consensus VSR 10M-Tick Chaos",
        target="consensus_vsr",
        rfc_scope="M12 VsrMachine, JPL Profile",
        vectors_and_chaos="View-change torture, tamper/WAL recovery, 10,000,000-tick VSR chaos, 50k zero-alloc",
    ),
)

EXTERNAL_TOOLS: tuple[tuple[str, list[str]], ...] = (
    ("curl", ["--version"]),
    ("h2spec", ["--version"]),
    ("h2load", ["--version"]),
    ("wrk", ["--version"]),
    ("redis-benchmark", ["--version"]),
)

TEST_LINE_RE = re.compile(r"^test\s+([A-Za-z0-9_:.-]+)\s+\.\.\.\s+(ok|FAILED|ignored)\s*$")
SUMMARY_RE = re.compile(
    r"test result:\s+(ok|FAILED)\.\s+(\d+)\s+passed;\s+(\d+)\s+failed;\s+(\d+)\s+ignored;"
    r"\s+(\d+)\s+measured;\s+(\d+)\s+filtered out;\s+finished in\s+([0-9.]+)s"
)
LEAK_NONZERO_RE = re.compile(r"leaked=([1-9]\d*)")
EXIT_73_RE = re.compile(r"(?:exit(?:ed with)?\s+(?:code\s+)?73|Some\(73\)|status=73)")
FAULT_RE = re.compile(
    r"(?:SIGSEGV|SIGBUS|SIGABRT|SIGILL|segmentation fault|bus error|abort trap|signal:\s*(?:4|6|10|11)\b)",
    re.IGNORECASE,
)


def run_cmd(
    cmd: list[str],
    *,
    env: dict[str, str] | None = None,
    cwd: Path | None = None,
    timeout: int | None = None,
) -> subprocess.CompletedProcess[str]:
    return subprocess.run(
        cmd,
        capture_output=True,
        text=True,
        env=env,
        cwd=cwd,
        timeout=timeout,
    )


def get_repo_revision(repo_root: Path) -> dict[str, str]:
    info: dict[str, str] = {"git_commit": "unknown", "jj_change_id": "unknown", "jj_parent_commit": "unknown"}
    if shutil.which("jj"):
        p = run_cmd(
            [
                "jj",
                "-R",
                str(repo_root),
                "log",
                "-r",
                "@",
                "--no-graph",
                "-T",
                'commit_id ++ "\\n" ++ change_id ++ "\\n"',
            ]
        )
        if p.returncode == 0:
            lines = [ln.strip() for ln in p.stdout.splitlines() if ln.strip()]
            if len(lines) >= 2:
                info["git_commit"] = lines[0]
                info["jj_change_id"] = lines[1]
        p2 = run_cmd(
            ["jj", "-R", str(repo_root), "log", "-r", "@-", "--no-graph", "-T", 'commit_id ++ "\\n"']
        )
        if p2.returncode == 0 and p2.stdout.strip():
            info["jj_parent_commit"] = p2.stdout.strip().splitlines()[0]
    elif shutil.which("git"):
        p = run_cmd(["git", "-C", str(repo_root), "rev-parse", "HEAD"])
        if p.returncode == 0 and p.stdout.strip():
            info["git_commit"] = p.stdout.strip()
    return info


def get_host_environment() -> dict[str, Any]:
    cpu = platform.processor() or platform.machine()
    mem_bytes: int | None = None
    if sys.platform == "darwin":
        p_cpu = run_cmd(["sysctl", "-n", "machdep.cpu.brand_string"])
        if p_cpu.returncode == 0 and p_cpu.stdout.strip():
            cpu = p_cpu.stdout.strip()
        p_mem = run_cmd(["sysctl", "-n", "hw.memsize"])
        if p_mem.returncode == 0 and p_mem.stdout.strip().isdigit():
            mem_bytes = int(p_mem.stdout.strip())
    return {
        "os": platform.platform(),
        "kernel": f"{platform.system()} {platform.release()}",
        "arch": platform.machine(),
        "cpu": cpu,
        "logical_cores": os.cpu_count() or 1,
        "memory_gib": round(mem_bytes / (1024**3), 1) if mem_bytes else None,
        "python": platform.python_version(),
        "timestamp_utc": datetime.datetime.now(datetime.timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ"),
    }


def resolve_cinch_bin(requested: str | None, repo_root: Path, release: bool) -> str | None:
    if requested:
        p = Path(requested)
        if p.is_file():
            return str(p)
        w = shutil.which(requested)
        if w:
            return w
    candidates = [
        repo_root / "seed" / "target" / "release" / "cinch",
        repo_root / "build" / "bootstrap" / "stage3" / "cinch",
        repo_root / "seed" / "target" / "debug" / "cinch",
    ]
    for cand in candidates:
        if cand.is_file():
            return str(cand)
    return shutil.which("cinch")


def _raise_stack_limit() -> None:
    try:
        soft, hard = resource.getrlimit(resource.RLIMIT_STACK)
        target = 64 * 1024 * 1024
        if hard == resource.RLIM_INFINITY:
            new_soft = max(soft, target)
        else:
            new_soft = min(hard, max(soft, target))
        if new_soft > soft:
            resource.setrlimit(resource.RLIMIT_STACK, (new_soft, hard))
    except Exception:
        pass


def run_suite(
    suite: SuiteSpec,
    repo_root: Path,
    release: bool,
    timeout_s: int,
) -> dict[str, Any]:
    seed_dir = repo_root / "seed"
    manifest = seed_dir / "Cargo.toml"
    cmd = ["cargo", "test", "--manifest-path", str(manifest), "--test", suite.target]
    if release:
        cmd.append("--release")

    env = dict(os.environ)
    env["CINCH_RC_DEBUG"] = "1"
    env["CINCH_LEAK_CHECK"] = "1"
    env.setdefault("RUST_MIN_STACK", "67108864")

    t0 = time.monotonic()
    try:
        proc = run_cmd(cmd, env=env, cwd=seed_dir, timeout=timeout_s)
        elapsed_s = time.monotonic() - t0
        timed_out = False
        returncode = proc.returncode
        stdout = proc.stdout
        stderr = proc.stderr
    except subprocess.TimeoutExpired as exc:
        elapsed_s = time.monotonic() - t0
        timed_out = True
        returncode = -1
        stdout = (exc.stdout or "") if isinstance(exc.stdout, str) else ""
        stderr = (exc.stderr or "") if isinstance(exc.stderr, str) else ""

    tests_detail: list[dict[str, str]] = []
    for line in stdout.splitlines():
        m = TEST_LINE_RE.match(line.strip())
        if m:
            tests_detail.append({"name": m.group(1), "status": m.group(2)})

    passed_count = sum(1 for t in tests_detail if t["status"] == "ok")
    failed_count = sum(1 for t in tests_detail if t["status"] == "FAILED")
    ignored_count = sum(1 for t in tests_detail if t["status"] == "ignored")
    harness_elapsed_s: float | None = None

    m_sum = SUMMARY_RE.search(stdout)
    if m_sum:
        passed_count = int(m_sum.group(2))
        failed_count = int(m_sum.group(3))
        ignored_count = int(m_sum.group(4))
        harness_elapsed_s = float(m_sum.group(7))

    combined = stdout + "\n" + stderr
    leaked_matches = LEAK_NONZERO_RE.findall(combined)
    leaks_detected = sum(int(x) for x in leaked_matches)
    exit_73_detected = bool(EXIT_73_RE.search(combined)) or returncode == 73
    fault_detected = bool(FAULT_RE.search(combined)) or (returncode < 0 and not timed_out)

    suite_passed = (
        not timed_out
        and returncode == 0
        and failed_count == 0
        and passed_count > 0
        and leaks_detected == 0
        and not exit_73_detected
        and not fault_detected
    )

    result: dict[str, Any] = {
        "index": suite.index,
        "domain": suite.domain,
        "target": suite.target,
        "rfc_scope": suite.rfc_scope,
        "vectors_and_chaos": suite.vectors_and_chaos,
        "passed": suite_passed,
        "returncode": returncode,
        "timed_out": timed_out,
        "tests_passed": passed_count,
        "tests_failed": failed_count,
        "tests_ignored": ignored_count,
        "tests_total": passed_count + failed_count + ignored_count,
        "wall_seconds": round(elapsed_s, 3),
        "harness_seconds": round(harness_elapsed_s, 3) if harness_elapsed_s is not None else None,
        "leaks_detected": leaks_detected,
        "exit_73_detected": exit_73_detected,
        "fault_detected": fault_detected,
        "rc_leak_checked": True,
        "tests": tests_detail,
    }
    if not suite_passed:
        result["stdout_tail"] = "\n".join(stdout.splitlines()[-40:])
        result["stderr_tail"] = "\n".join(stderr.splitlines()[-40:])
    return result


def detect_external_tools() -> list[dict[str, Any]]:
    tools: list[dict[str, Any]] = []
    for name, ver_args in EXTERNAL_TOOLS:
        path = shutil.which(name)
        if not path:
            tools.append({"tool": name, "available": False, "path": None, "version": None, "features": []})
            continue
        version_line = ""
        features: list[str] = []
        try:
            proc = run_cmd([path, *ver_args], timeout=10)
            out = (proc.stdout + "\n" + proc.stderr).strip()
            lines = [ln.strip() for ln in out.splitlines() if ln.strip()]
            if lines:
                version_line = lines[0]
            if name == "curl":
                for ln in lines:
                    if ln.startswith("Features:"):
                        features = ln.split(":", 1)[1].strip().split()
        except Exception as exc:
            version_line = f"error probing version: {exc}"
        tools.append(
            {
                "tool": name,
                "available": True,
                "path": path,
                "version": version_line,
                "features": features,
            }
        )
    return tools


LIVE_CURL_PROBE_CINCH = r"""-- Short-lived live Net.Http.Server probe for external `curl` interop testing.
module Main where

  import Data.Bool
  import Data.Bytes
  import Data.Core
  import Data.Nat
  import Data.Result
  import Data.String
  import Engine.Reactor.Darwin
  import Engine.Types
  import Net.Http.Router
  import Net.Http.Server
  import Prim.Sys.Io.Darwin

  foreign import ccall "usleep" c-usleep :: U32 ->{IO} I32

  u16-digit-byte :: U16 -> U8
  u16-digit-byte d = wrapping-i64-to-u8 (wrapping-add-i64 48 (wrapping-u64-to-i64 (u16-to-u64 d)))

  write-port-file :: String -> U16 ->{IO, MVar} Bool
  write-port-file path port =
    let pb = string-to-bytes path in
    case darwin-open-direct pb (wrapping-i64-to-i32 (bit-or-i64 (bit-or-i64 o-rdwr o-creat) o-trunc)) of
      Err _ -> False
      Ok fd ->
        let buf = bytes-new 8 in
        let d4 = div-u16 port 10000 in
        let r4 = rem-u16 port 10000 in
        let d3 = div-u16 r4 1000 in
        let r3 = rem-u16 r4 1000 in
        let d2 = div-u16 r3 100 in
        let r2 = rem-u16 r3 100 in
        let d1 = div-u16 r2 10 in
        let d0 = rem-u16 r2 10 in
        let _0 = if 0 < bytes-len buf then bytes-set-u8 buf 0 (u16-digit-byte d4) else () in
        let _1 = if 1 < bytes-len buf then bytes-set-u8 buf 1 (u16-digit-byte d3) else () in
        let _2 = if 2 < bytes-len buf then bytes-set-u8 buf 2 (u16-digit-byte d2) else () in
        let _3 = if 3 < bytes-len buf then bytes-set-u8 buf 3 (u16-digit-byte d1) else () in
        let _4 = if 4 < bytes-len buf then bytes-set-u8 buf 4 (u16-digit-byte d0) else () in
        let _5 = if 5 < bytes-len buf then bytes-set-u8 buf 5 10 else () in
        let wr = sys-held buf (darwin-pwrite-dma fd (bytes-data buf) 6 0) in
        let _cl = darwin-close-fd fd in
        eq-i32 wr 6

  build-probe-router :: Unit ->{IO, MVar} Result String RouterFrozen
  build-probe-router _ =
    let b0 = router-builder-new () in
    case router-add b0 route-method-get "/plaintext" 1 of
      Err e -> Err e
      Ok b1 -> case router-add b1 route-method-get "/json" 2 of
        Err e -> Err e
        Ok b2 -> case router-add b2 route-method-get "/users/:id" 3 of
          Err e -> Err e
          Ok b3 -> router-freeze b3

  drain-ticks :: HttpServer -> U32 ->{IO, MVar} Unit
  drain-ticks srv n =
    if eq-u32 n 0 then ()
    else
      let _tk = http-server-worker-tick srv 0 0 in
      let _sl = c-usleep 1000 in
      drain-ticks srv (wrapping-sub-u32 n 1)

  serve-loop :: HttpServer -> U64 -> U32 ->{IO, MVar} Bool
  serve-loop srv target-reqs rem-ticks =
    let st = http-server-stats srv in
    let total = wrapping-add-u64 st.stats-h1-requests st.stats-h2-requests in
    if ge-u64 total target-reqs then
      let _dr = drain-ticks srv 80 in
      True
    else if eq-u32 rem-ticks 0 then
      False
    else
      let _tk = http-server-worker-tick srv 0 0 in
      let _sl = c-usleep 1000 in
      serve-loop srv target-reqs (wrapping-sub-u32 rem-ticks 1)

  main :: Unit ->{IO, MVar} Int
  main _ =
    case build-probe-router () of
      Err _ -> 10
      Ok router ->
        let cfg = http-server-config-with-alt-svc 1 86400 (http-server-config-default ()) in
        case http-server-new cfg router of
          Err _ ->
            let _fr = router-destroy router in
            11
          Ok srv ->
            let _r1 = http-server-bind-inline-route srv 1 200 "text/plain" "Hello, World!" in
            let _r2 = http-server-bind-inline-route srv 2 200 "application/json" "{\"message\":\"Hello, World!\"}" in
            let _r3 = http-server-bind-param-route srv 3 200 "text/plain" "user:" "" in
            let port = http-server-port srv in
            let ok-port = write-port-file "__PORT_FILE__" port in
            let ok-served = if ok-port then serve-loop srv __TARGET_REQS__ 10000 else False in
            let _fs = http-server-destroy srv in
            let _fr = router-destroy router in
            if ok-served then 0 else 12
"""


def run_live_curl_probe(
    repo_root: Path,
    cinch_bin: str | None,
    curl_info: dict[str, Any],
) -> dict[str, Any]:
    if not curl_info.get("available"):
        return {
            "executed": False,
            "passed": True,
            "skipped": True,
            "reason": "curl not found in PATH",
            "checks": [],
        }
    if not cinch_bin:
        return {
            "executed": False,
            "passed": False,
            "skipped": False,
            "reason": "cinch compiler binary not found (build seed first)",
            "checks": [],
        }

    curl_path = str(curl_info["path"])
    supports_h2 = "HTTP2" in (curl_info.get("features") or [])

    probe_specs: list[dict[str, Any]] = [
        {
            "name": "curl_http1_1_plaintext",
            "protocol": "HTTP/1.1",
            "args": ["-sS", "-i", "--max-time", "5", "--http1.1"],
            "path": "/plaintext",
            "expect_status": "HTTP/1.1 200 OK",
            "expect_substrings": ["Hello, World!", "Alt-Svc: h3=", "Date: "],
        },
        {
            "name": "curl_http1_1_json",
            "protocol": "HTTP/1.1",
            "args": ["-sS", "-i", "--max-time", "5", "--http1.1"],
            "path": "/json",
            "expect_status": "HTTP/1.1 200 OK",
            "expect_substrings": ["application/json", '{"message":"Hello, World!"}'],
        },
        {
            "name": "curl_http1_1_radix_param",
            "protocol": "HTTP/1.1",
            "args": ["-sS", "-i", "--max-time", "5", "--http1.1"],
            "path": "/users/42",
            "expect_status": "HTTP/1.1 200 OK",
            "expect_substrings": ["user:42"],
        },
    ]
    if supports_h2:
        probe_specs.append(
            {
                "name": "curl_http2_prior_knowledge_plaintext",
                "protocol": "HTTP/2 (h2c)",
                "args": ["-sS", "-i", "--max-time", "5", "--http2-prior-knowledge"],
                "path": "/plaintext",
                "expect_status": "HTTP/2 200",
                "expect_substrings": ["Hello, World!"],
            }
        )

    t0 = time.monotonic()
    with tempfile.TemporaryDirectory(prefix="cinch_w7_curl_probe_") as td:
        tdir = Path(td)
        port_file = tdir / "probe.port"
        main_cinch = tdir / "Main.cinch"
        probe_bin = tdir / "curl-probe-server"

        src = (
            LIVE_CURL_PROBE_CINCH.replace("__PORT_FILE__", str(port_file))
            .replace("__TARGET_REQS__", str(len(probe_specs)))
        )
        main_cinch.write_text(src, encoding="utf-8")

        build_env = dict(os.environ)
        build_env["RUST_MIN_STACK"] = "67108864"
        build_proc = subprocess.run(
            [cinch_bin, "build", str(main_cinch), "-o", str(probe_bin)],
            capture_output=True,
            text=True,
            env=build_env,
            cwd=repo_root,
            timeout=120,
            preexec_fn=_raise_stack_limit,
        )
        if build_proc.returncode != 0 or not probe_bin.is_file():
            return {
                "executed": True,
                "passed": False,
                "skipped": False,
                "reason": f"failed to build live curl probe server (exit {build_proc.returncode})",
                "build_stderr": build_proc.stderr.strip()[-1000:],
                "checks": [],
                "wall_seconds": round(time.monotonic() - t0, 3),
            }

        srv_env = dict(os.environ)
        srv_env["CINCH_RC_DEBUG"] = "1"
        srv_env["CINCH_LEAK_CHECK"] = "1"
        srv_env["CINCH_HEAP_LIMIT"] = "128M"

        srv_proc = subprocess.Popen(
            [str(probe_bin)],
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            text=True,
            env=srv_env,
        )

        checks: list[dict[str, Any]] = []
        port: int | None = None
        try:
            deadline = time.monotonic() + 5.0
            while time.monotonic() < deadline:
                if port_file.is_file():
                    raw = port_file.read_text(encoding="utf-8").strip()
                    if raw.isdigit() and int(raw) > 0:
                        port = int(raw)
                        break
                if srv_proc.poll() is not None:
                    break
                time.sleep(0.02)

            if port is None:
                srv_proc.kill()
                out, err = srv_proc.communicate(timeout=5)
                return {
                    "executed": True,
                    "passed": False,
                    "skipped": False,
                    "reason": "live probe server did not publish bound loopback port",
                    "server_stdout": out.strip(),
                    "server_stderr": err.strip(),
                    "checks": [],
                    "wall_seconds": round(time.monotonic() - t0, 3),
                }

            for spec in probe_specs:
                url = f"http://127.0.0.1:{port}{spec['path']}"
                cp = run_cmd([curl_path, *spec["args"], url], timeout=10)
                status_ok = spec["expect_status"] in cp.stdout
                missing = [s for s in spec["expect_substrings"] if s not in cp.stdout]
                chk_ok = cp.returncode == 0 and status_ok and len(missing) == 0
                checks.append(
                    {
                        "name": spec["name"],
                        "protocol": spec["protocol"],
                        "url": f"http://127.0.0.1:<ephemeral>{spec['path']}",
                        "returncode": cp.returncode,
                        "status_matched": status_ok,
                        "missing_substrings": missing,
                        "passed": chk_ok,
                        "stderr": cp.stderr.strip(),
                    }
                )

            try:
                srv_out, srv_err = srv_proc.communicate(timeout=10)
            except subprocess.TimeoutExpired:
                srv_proc.kill()
                srv_out, srv_err = srv_proc.communicate(timeout=5)
        finally:
            if srv_proc.poll() is None:
                srv_proc.kill()
                srv_proc.wait()

        leak_clean = "cinch-leak: live=0 immortal=0 leaked=0" in srv_err
        exit_73 = srv_proc.returncode == 73 or bool(EXIT_73_RE.search(srv_err))
        all_checks_ok = all(c["passed"] for c in checks) and len(checks) == len(probe_specs)
        overall_ok = all_checks_ok and srv_proc.returncode == 0 and leak_clean and not exit_73

        return {
            "executed": True,
            "passed": overall_ok,
            "skipped": False,
            "server_returncode": srv_proc.returncode,
            "server_leak_clean": leak_clean,
            "server_exit_73": exit_73,
            "server_stderr": srv_err.strip(),
            "checks": checks,
            "wall_seconds": round(time.monotonic() - t0, 3),
        }


def print_human_report(summary: dict[str, Any]) -> None:
    print("Cinch High-Throughput Engine — Wave 7 Protocol Conformance, Fuzzing & Chaos Suite")
    print("=" * 116)
    print(
        f"{'#':>2}  {'Suite Target':<20} {'Domain':<34} {'Tests':>9} {'Time(s)':>9} "
        f"{'Leaks':>6} {'Faults':>6} {'Status':>8}"
    )
    print("-" * 116)
    for r in summary["suites"]:
        tests_str = f"{r['tests_passed']}/{r['tests_total']}"
        faults = int(r["fault_detected"]) + int(r["exit_73_detected"])
        status = "PASS" if r["passed"] else ("TIMEOUT" if r["timed_out"] else "FAIL")
        print(
            f"{r['index']:>2}  {r['target']:<20} {r['domain']:<34} {tests_str:>9} "
            f"{r['wall_seconds']:>9.2f} {r['leaks_detected']:>6d} {faults:>6d} {status:>8}"
        )
    print("-" * 116)
    tot = summary["totals"]
    suites_str = f"{tot['suites_passed']}/{tot['suites_total']} suites passed"
    tests_tot_str = f"{tot['tests_passed']}/{tot['tests_total']}"
    overall_str = "PASS" if summary["passed"] else "FAIL"
    print(
        f"    {'TOTAL':<20} {suites_str:<34} "
        f"{tests_tot_str:>9} {tot['wall_seconds']:>9.2f} "
        f"{tot['leaks_detected']:>6d} {tot['faults_detected'] + tot['exit_73_detected']:>6d} "
        f"{overall_str:>8}"
    )
    print("=" * 116)

    print("\nExternal Interop Tool Availability:")
    for t in summary["external_tools"]:
        if t["available"]:
            print(f"  [FOUND]   {t['tool']:<16} {t['path']} ({t['version']})")
        else:
            print(f"  [MISSING] {t['tool']:<16} not installed in PATH")

    probe = summary["live_curl_probe"]
    print("\nLive External `curl` Interop Probe:")
    if probe.get("skipped"):
        print(f"  [SKIP] {probe.get('reason')}")
    else:
        if probe.get("reason"):
            print(f"  [INFO] {probe.get('reason')}")
        if probe.get("build_stderr"):
            print(f"  [BUILD STDERR] {probe.get('build_stderr')}")
        for chk in probe.get("checks", []):
            st = "PASS" if chk["passed"] else "FAIL"
            extra = ""
            if not chk["passed"]:
                extra = f" rc={chk['returncode']} status_ok={chk['status_matched']} missing={chk['missing_substrings']}"
            print(f"  [{st}] {chk['name']:<38} {chk['protocol']:<14} {chk['url']}{extra}")
        leak_str = "leaked=0" if probe.get("server_leak_clean") else "LEAK/MISSING"
        print(
            f"  Server teardown: exit={probe.get('server_returncode')} "
            f"CINCH_RC_DEBUG=1 CINCH_LEAK_CHECK=1 ({leak_str}) in {probe.get('wall_seconds', 0):.2f}s"
        )
        if not probe.get("passed") and probe.get("server_stderr"):
            print(f"  [SERVER STDERR] {probe.get('server_stderr')}")

    print(f"\nOverall Wave 7 Conformance Gate: {'PASS' if summary['passed'] else 'FAIL'}")


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(
        description="Run Wave 7 protocol conformance, security corpus, chaos, and interop suites."
    )
    parser.add_argument(
        "--repo-root",
        type=Path,
        default=REPO_ROOT,
        help="Repository root (default: auto-detected from script location)",
    )
    parser.add_argument(
        "--suite",
        action="append",
        default=[],
        help="Run only the specified suite target(s) (repeatable, e.g. --suite net_http_v1)",
    )
    parser.add_argument(
        "--release",
        action="store_true",
        help="Run cargo test with --release",
    )
    parser.add_argument(
        "--timeout",
        type=int,
        default=600,
        help="Per-suite timeout in seconds (default: 600)",
    )
    parser.add_argument(
        "--cinch",
        default=None,
        help="Optional explicit path to cinch binary for the live curl probe",
    )
    parser.add_argument(
        "--skip-curl-probe",
        action="store_true",
        help="Skip compiling/running the live external curl probe",
    )
    parser.add_argument(
        "--only-curl-probe",
        action="store_true",
        help="Run only external tool detection and the live curl interop probe",
    )
    parser.add_argument(
        "--json",
        action="store_true",
        help="Emit pure JSON summary to stdout",
    )
    parser.add_argument(
        "--json-out",
        type=Path,
        default=None,
        help="Write JSON summary to file",
    )
    args = parser.parse_args(argv)

    repo_root = args.repo_root.resolve()
    selected = [] if args.only_curl_probe else list(SUITES)
    if args.suite and not args.only_curl_probe:
        want = set(args.suite)
        known = {s.target for s in SUITES}
        unknown = sorted(want - known)
        if unknown:
            print(f"error: unknown suite target(s): {', '.join(unknown)}", file=sys.stderr)
            return 2
        selected = [s for s in SUITES if s.target in want]

    overall_t0 = time.monotonic()
    suite_results: list[dict[str, Any]] = []
    for spec in selected:
        if not args.json:
            print(
                f"[{spec.index:02d}/{len(SUITES):02d}] Running {spec.target} ({spec.domain})...",
                file=sys.stderr,
                flush=True,
            )
        res = run_suite(spec, repo_root=repo_root, release=args.release, timeout_s=args.timeout)
        suite_results.append(res)
        if not args.json:
            st = "PASS" if res["passed"] else "FAIL"
            print(
                f"        -> {st}: {res['tests_passed']}/{res['tests_total']} passed in {res['wall_seconds']:.2f}s "
                f"(leaks={res['leaks_detected']}, exit73={res['exit_73_detected']})",
                file=sys.stderr,
                flush=True,
            )

    external_tools = detect_external_tools()
    curl_info = next((t for t in external_tools if t["tool"] == "curl"), {"available": False})
    cinch_bin = resolve_cinch_bin(args.cinch, repo_root, release=args.release)

    if args.skip_curl_probe:
        live_probe: dict[str, Any] = {
            "executed": False,
            "passed": True,
            "skipped": True,
            "reason": "skipped via --skip-curl-probe",
            "checks": [],
        }
    else:
        if not args.json:
            print("[INTEROP] Running live external curl probe against Net.Http.Server...", file=sys.stderr, flush=True)
        live_probe = run_live_curl_probe(repo_root, cinch_bin, curl_info)

    total_wall = round(time.monotonic() - overall_t0, 3)
    totals = {
        "suites_total": len(suite_results),
        "suites_passed": sum(1 for r in suite_results if r["passed"]),
        "suites_failed": sum(1 for r in suite_results if not r["passed"]),
        "tests_total": sum(r["tests_total"] for r in suite_results),
        "tests_passed": sum(r["tests_passed"] for r in suite_results),
        "tests_failed": sum(r["tests_failed"] for r in suite_results),
        "tests_ignored": sum(r["tests_ignored"] for r in suite_results),
        "leaks_detected": sum(r["leaks_detected"] for r in suite_results)
        + (0 if live_probe.get("skipped") or live_probe.get("server_leak_clean", False) else 1),
        "exit_73_detected": sum(int(r["exit_73_detected"]) for r in suite_results)
        + (1 if live_probe.get("server_exit_73", False) else 0),
        "faults_detected": sum(int(r["fault_detected"]) for r in suite_results),
        "wall_seconds": total_wall,
    }

    overall_passed = (
        totals["suites_failed"] == 0
        and totals["tests_failed"] == 0
        and totals["leaks_detected"] == 0
        and totals["exit_73_detected"] == 0
        and totals["faults_detected"] == 0
        and bool(live_probe.get("passed", False))
    )

    summary: dict[str, Any] = {
        "schema_version": 1,
        "wave": "W7-conformance",
        "passed": overall_passed,
        "repo_root": str(repo_root),
        "revision": get_repo_revision(repo_root),
        "environment": get_host_environment(),
        "cinch_bin": cinch_bin,
        "release_mode": args.release,
        "totals": totals,
        "suites": suite_results,
        "external_tools": external_tools,
        "live_curl_probe": live_probe,
    }

    if args.json_out:
        args.json_out.parent.mkdir(parents=True, exist_ok=True)
        args.json_out.write_text(json.dumps(summary, indent=2) + "\n", encoding="utf-8")

    if args.json:
        print(json.dumps(summary, indent=2))
    else:
        print_human_report(summary)

    return 0 if overall_passed else 1


if __name__ == "__main__":
    raise SystemExit(main())

"""End-to-end JSON-RPC stdio tests for the self-hosted Stage 3 `cinch lsp` server
and interactive Lean-style Proof Goal Inspection (`textDocument/hover`,
`cinch/proofGoal`, and `cinch/proofGoals`)."""
from __future__ import annotations

import json
import os
from pathlib import Path
import subprocess
import sys
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import bootstrap


def find_stage_compiler() -> Path | None:
    for stage in ("stage3", "stage2", "stage1"):
        candidate = bootstrap.BUILD / stage / "cinch"
        if candidate.is_file() and os.access(candidate, os.X_OK):
            return candidate
    return None


def find_base_package() -> Path | None:
    for stage in ("stage3", "stage2", "stage1"):
        pkg = bootstrap.BUILD / stage / "base.cpk"
        if pkg.is_file():
            return pkg
    try:
        return bootstrap.runtime_provider()["interface_package"]
    except Exception:
        return None


class LspClient:
    """Real stdio JSON-RPC 2.0 client speaking Content-Length framing to Stage 3 `cinch lsp`."""

    def __init__(self, compiler: Path, base_pkg: Path, root_uri: str = "file:///workspace"):
        env = bootstrap.environment()
        env["CINCH_LEAK_CHECK"] = "1"
        self.proc = subprocess.Popen(
            [str(compiler), "--interfaces", str(base_pkg), "lsp"],
            stdin=subprocess.PIPE,
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            env=env,
        )
        self.next_id = 0
        self.notes: list[dict] = []
        self.root_uri = root_uri

    def _send(self, payload: dict) -> None:
        raw = json.dumps(payload).encode("utf-8")
        frame = f"Content-Length: {len(raw)}\r\n\r\n".encode("ascii") + raw
        assert self.proc.stdin is not None
        self.proc.stdin.write(frame)
        self.proc.stdin.flush()

    def _recv(self) -> dict:
        assert self.proc.stdout is not None
        content_length: int | None = None
        while True:
            line = self.proc.stdout.readline()
            if not line:
                stderr = self.proc.stderr.read().decode("utf-8", errors="replace") if self.proc.stderr else ""
                raise RuntimeError(f"LSP server exited unexpectedly (rc={self.proc.poll()}): {stderr}")
            text = line.decode("ascii", errors="replace").strip()
            if text == "":
                break
            if text.lower().startswith("content-length:"):
                content_length = int(text.split(":", 1)[1].strip())
        assert content_length is not None, "missing Content-Length header"
        body = self.proc.stdout.read(content_length)
        assert len(body) == content_length, f"truncated body: {len(body)} != {content_length}"
        return json.loads(body.decode("utf-8"))

    def request(self, method: str, params: dict | None = None) -> dict:
        self.next_id += 1
        req_id = self.next_id
        self._send({"jsonrpc": "2.0", "id": req_id, "method": method, "params": params})
        while True:
            msg = self._recv()
            if msg.get("id") == req_id:
                return msg
            self.notes.append(msg)

    def notify(self, method: str, params: dict | None = None) -> None:
        self._send({"jsonrpc": "2.0", "method": method, "params": params})

    def wait_diagnostics(self, uri_suffix: str) -> dict:
        for i, note in enumerate(self.notes):
            if (
                note.get("method") == "textDocument/publishDiagnostics"
                and note.get("params", {}).get("uri", "").endswith(uri_suffix)
            ):
                return self.notes.pop(i)
        while True:
            msg = self._recv()
            if (
                msg.get("method") == "textDocument/publishDiagnostics"
                and msg.get("params", {}).get("uri", "").endswith(uri_suffix)
            ):
                return msg
            self.notes.append(msg)

    def initialize(self) -> dict:
        resp = self.request(
            "initialize",
            {"processId": None, "rootUri": self.root_uri, "capabilities": {}},
        )
        self.notify("initialized", {})
        return resp

    def did_open(self, uri: str, text: str) -> dict:
        self.notify(
            "textDocument/didOpen",
            {
                "textDocument": {
                    "uri": uri,
                    "languageId": "cinch",
                    "version": 1,
                    "text": text,
                }
            },
        )
        return self.wait_diagnostics(uri)

    def did_change(self, uri: str, text: str, version: int = 2) -> dict:
        self.notify(
            "textDocument/didChange",
            {
                "textDocument": {"uri": uri, "version": version},
                "contentChanges": [{"text": text}],
            },
        )
        return self.wait_diagnostics(uri)

    def did_close(self, uri: str) -> dict:
        self.notify("textDocument/didClose", {"textDocument": {"uri": uri}})
        return self.wait_diagnostics(uri)

    def close(self) -> int:
        self.request("shutdown", None)
        self.notify("exit", None)
        if self.proc.stdin:
            self.proc.stdin.close()
        rc = self.proc.wait(timeout=15)
        if self.proc.stderr:
            self.proc.stderr.close()
        if self.proc.stdout:
            self.proc.stdout.close()
        return rc


def find_pos(src: str, needle: str, offset: int = 0) -> tuple[int, int]:
    """Return 0-based (line, character) of `needle` plus `offset`."""
    for line_idx, line in enumerate(src.splitlines()):
        col = line.find(needle)
        if col >= 0:
            return (line_idx, col + offset)
    raise AssertionError(f"needle {needle!r} not found in source")


class Stage3LspUnitTests(unittest.TestCase):
    def test_lsp_modules_and_cli_wired(self):
        sources = bootstrap.collect_compiler_sources()
        self.assertIn("Cinch.ProofGoals.cinch", sources)
        self.assertIn("Cinch.Lsp.cinch", sources)
        main_src = sources["Main.cinch"].decode("utf-8")
        self.assertIn("Cinch.Lsp", main_src)
        self.assertIn('"lsp"', main_src)


class Stage3LspIntegrationTests(unittest.TestCase):
    def setUp(self):
        self.compiler = find_stage_compiler()
        self.base_pkg = find_base_package()
        if self.compiler is None or self.base_pkg is None:
            self.skipTest("built stage compiler or base.cpk not available")

    def _start(self) -> LspClient:
        client = LspClient(self.compiler, self.base_pkg)
        self.addCleanup(self._cleanup_client, client)
        return client

    def _cleanup_client(self, client: LspClient) -> None:
        if client.proc.poll() is None:
            try:
                client.close()
            except Exception:
                client.proc.kill()
                client.proc.wait(timeout=5)

    def test_initialize_capabilities_and_shutdown(self):
        client = self._start()
        init = client.initialize()
        caps = init["result"]["capabilities"]
        self.assertEqual(caps["textDocumentSync"], 1)
        self.assertTrue(caps["hoverProvider"])
        self.assertTrue(caps["definitionProvider"])
        self.assertTrue(caps["completionProvider"]["triggerCharacters"] == ["."])
        self.assertTrue(caps["semanticTokensProvider"]["full"])
        self.assertTrue(caps["experimental"]["proofGoalProvider"])
        # Unknown request returns -32601
        unknown = client.request("textDocument/rename", {})
        self.assertEqual(unknown["error"]["code"], -32601)
        self.assertEqual(client.close(), 0)

    def test_proved_tactics_hover_and_cursor_anywhere_in_span(self):
        src = (
            "module Main where\n"
            "  proof ground-bound :: 16384 + 22 <= 16645\n"
            "  proof ground-bound = by decide\n\n"
            "  proof frame-bound :: (n :: Nat) -> (h :: n <= 16384) -> n + 22 <= 16406\n"
            "  proof frame-bound n h = by omega\n\n"
            "  direct :: (i :: Nat) -> (n :: Nat) -> Option (Fin n)\n"
            "  direct i n = case decide (i < n) of\n"
            "    Yes bound -> Some (Fin i (Proof.search \"assumption\"))\n"
            "    No _ -> None\n\n"
            "  main :: Int\n"
            "  main = 0\n"
        )
        client = self._start()
        client.initialize()
        uri = "file:///workspace/Main.cinch"
        note = client.did_open(uri, src)
        self.assertEqual(note["params"]["diagnostics"], [], note)

        # Hover at `by`, at space, and mid-word inside `omega`
        for offset in (0, 2, 5, 7):
            line, col = find_pos(src, "by omega", offset)
            hover = client.request(
                "textDocument/hover",
                {"textDocument": {"uri": uri}, "position": {"line": line, "character": col}},
            )
            md = hover["result"]["contents"]["value"]
            self.assertIn("Proved by `omega`", md, f"offset={offset}: {md}")
            self.assertIn("⊢", md)
            self.assertIn("h : n <= 16384", md)

            goal_resp = client.request(
                "cinch/proofGoal",
                {"textDocument": {"uri": uri}, "position": {"line": line, "character": col}},
            )
            goals = goal_resp["result"]["goals"]
            self.assertEqual(len(goals), 1, goals)
            g = goals[0]
            self.assertEqual(g["status"]["kind"], "proved")
            self.assertEqual(g["status"]["byTactic"], "omega")
            self.assertEqual(g["declaration"], "frame-bound")
            self.assertTrue(any(h["name"] == "h" and h["status"] == "active" for h in g["hypotheses"]), g)

        # Cursor inside `Proof.search "assumption"`
        line, col = find_pos(src, 'Proof.search "assumption"', 14)
        goal_resp = client.request(
            "cinch/proofGoal",
            {"textDocument": {"uri": uri}, "position": {"line": line, "character": col}},
        )
        goals = goal_resp["result"]["goals"]
        self.assertEqual(len(goals), 1, goals)
        self.assertEqual(goals[0]["status"]["kind"], "proved")
        self.assertEqual(goals[0]["status"]["byTactic"], "assumption")
        self.assertTrue(any(h["name"] == "bound" for h in goals[0]["hypotheses"]), goals[0])

    def test_failing_proof_and_proof_goals_list(self):
        src = (
            "module Main where\n"
            "  bad :: (i :: Nat) -> (n :: Nat) -> Fin n\n"
            "  bad i n = Fin i (by omega)\n\n"
            "  good :: (n :: Nat) -> (h :: n <= 10) -> n + 1 <= 11\n"
            "  good n h = by omega\n\n"
            "  main :: Int\n"
            "  main = 0\n"
        )
        client = self._start()
        client.initialize()
        uri = "file:///workspace/Main.cinch"
        note = client.did_open(uri, src)
        self.assertTrue(len(note["params"]["diagnostics"]) >= 1, note)

        # Hover & cinch/proofGoal on the failing proof STILL show the live goal!
        line, col = find_pos(src, "by omega", 3)
        hover = client.request(
            "textDocument/hover",
            {"textDocument": {"uri": uri}, "position": {"line": line, "character": col}},
        )
        md = hover["result"]["contents"]["value"]
        self.assertIn("Unsolved goal", md)
        self.assertIn("⊢ i < n", md)

        goal_resp = client.request(
            "cinch/proofGoal",
            {"textDocument": {"uri": uri}, "position": {"line": line, "character": col}},
        )
        goals = goal_resp["result"]["goals"]
        self.assertEqual(len(goals), 1, goals)
        self.assertEqual(goals[0]["status"]["kind"], "failed")
        self.assertEqual(goals[0]["goal"], "i < n")
        self.assertEqual(goals[0]["declaration"], "bad")

        # cinch/proofGoals returns BOTH the failing goal AND the later proved goal in order!
        all_resp = client.request("cinch/proofGoals", {"textDocument": {"uri": uri}})
        all_goals = all_resp["result"]["goals"]
        self.assertEqual(len(all_goals), 2, all_goals)
        self.assertEqual(all_goals[0]["declaration"], "bad")
        self.assertEqual(all_goals[0]["status"]["kind"], "failed")
        self.assertEqual(all_goals[1]["declaration"], "good")
        self.assertEqual(all_goals[1]["status"]["kind"], "proved")

    def test_stale_mutable_fact_shows_invalidated_hypothesis(self):
        src = (
            "module Main where\n"
            "  unsafe :: forall region. Mut region Nat -> Option (Fin 5)\n"
            "  unsafe m = case decide (copyOut m < 5) of\n"
            "    Yes bound -> let u = refSet m 9 in Some (Fin (copyOut m) (by omega))\n"
            "    No _ -> None\n\n"
            "  main :: Int\n"
            "  main = 0\n"
        )
        client = self._start()
        client.initialize()
        uri = "file:///workspace/Main.cinch"
        note = client.did_open(uri, src)
        self.assertTrue(any("stale evidence" in d["message"] for d in note["params"]["diagnostics"]), note)

        line, col = find_pos(src, "by omega", 4)
        hover = client.request(
            "textDocument/hover",
            {"textDocument": {"uri": uri}, "position": {"line": line, "character": col}},
        )
        md = hover["result"]["contents"]["value"]
        self.assertIn("Unsolved goal", md)
        self.assertIn("invalidated", md)
        self.assertIn("stale evidence", md)

        goal_resp = client.request(
            "cinch/proofGoal",
            {"textDocument": {"uri": uri}, "position": {"line": line, "character": col}},
        )
        g = goal_resp["result"]["goals"][0]
        self.assertEqual(g["status"]["kind"], "failed")
        self.assertIn("stale evidence", g["status"]["reason"])
        invalidated = [h for h in g["hypotheses"] if h["status"] == "invalidated"]
        self.assertTrue(len(invalidated) >= 1, g["hypotheses"])
        self.assertIn("stale evidence", invalidated[0]["invalidationDetail"])

    def test_multistep_tactic_block_reports_per_step_outcomes(self):
        src = (
            "module Main where\n"
            "  safe-block :: (i :: Nat) -> (j :: Nat) -> (n :: Nat) -> Option (Fin n)\n"
            "  safe-block i j n = if i <= j then\n"
            "    if j + 1 <= n then Some (Fin i (by { refl; assumption; linear })) else None\n"
            "    else None\n\n"
            "  main :: Int\n"
            "  main = 0\n"
        )
        client = self._start()
        client.initialize()
        uri = "file:///workspace/Main.cinch"
        note = client.did_open(uri, src)
        self.assertEqual(note["params"]["diagnostics"], [], note)

        # Hover on `assumption` inside `by { refl; assumption; linear }`
        line, col = find_pos(src, "assumption", 2)
        hover = client.request(
            "textDocument/hover",
            {"textDocument": {"uri": uri}, "position": {"line": line, "character": col}},
        )
        md = hover["result"]["contents"]["value"]
        self.assertIn("Proved by `linear`", md)
        self.assertIn("Tactic trace", md)

        goal_resp = client.request(
            "cinch/proofGoal",
            {"textDocument": {"uri": uri}, "position": {"line": line, "character": col}},
        )
        g = goal_resp["result"]["goals"][0]
        self.assertEqual(g["status"]["kind"], "proved")
        self.assertEqual(g["status"]["byTactic"], "linear")
        self.assertEqual(
            [(s["tactic"], s["outcome"]) for s in g["steps"]],
            [("refl", "failed"), ("assumption", "failed"), ("linear", "succeeded")],
        )

    def test_proof_hole_and_value_hole(self):
        src = (
            "module Main where\n"
            "  proof-hole :: (i :: Nat) -> (n :: Nat) -> Fin n\n"
            "  proof-hole i n = Fin i _\n\n"
            "  val-hole :: Int -> String\n"
            "  val-hole x = _\n\n"
            "  main :: Int\n"
            "  main = 0\n"
        )
        client = self._start()
        client.initialize()
        uri = "file:///workspace/Main.cinch"
        client.did_open(uri, src)

        all_resp = client.request("cinch/proofGoals", {"textDocument": {"uri": uri}})
        goals = all_resp["result"]["goals"]
        self.assertEqual(len(goals), 2, goals)
        self.assertEqual(goals[0]["siteKind"], "proofHole")
        self.assertEqual(goals[0]["status"]["kind"], "hole")
        self.assertEqual(goals[0]["goal"], "i < n")
        self.assertEqual(goals[1]["siteKind"], "valueHole")
        self.assertEqual(goals[1]["status"]["kind"], "hole")
        self.assertEqual(goals[1]["goal"], "String")

    def test_multifile_workspace_hover_definition_completion_and_semantic_tokens(self):
        util_src = (
            "module Util where\n"
            "  export double, quad\n"
            "  double :: Int -> Int\n"
            "  double n = n + n\n"
            "  quad :: Int -> Int\n"
            "  quad n = double (double n)\n"
        )
        main_src = (
            "module Main where\n"
            "  import Util\n"
            "  -- entry point\n"
            "  proof ok :: 1 + 1 == 2\n"
            "  proof ok = by decide\n"
            "  main :: Int\n"
            "  main = quad 21\n"
        )
        client = self._start()
        client.initialize()
        util_uri = "file:///workspace/Util.cinch"
        main_uri = "file:///workspace/Main.cinch"

        n1 = client.did_open(util_uri, util_src)
        self.assertEqual(n1["params"]["diagnostics"], [], n1)
        n2 = client.did_open(main_uri, main_src)
        self.assertEqual(n2["params"]["diagnostics"], [], n2)

        # Symbol hover on `quad` in Main.cinch
        line, col = find_pos(main_src, "quad 21")
        hover = client.request(
            "textDocument/hover",
            {"textDocument": {"uri": main_uri}, "position": {"line": line, "character": col}},
        )
        self.assertIn("quad ::", hover["result"]["contents"]["value"])
        self.assertIn("Int", hover["result"]["contents"]["value"])

        # Cross-file go-to-definition from Main.cinch to Util.cinch
        defn = client.request(
            "textDocument/definition",
            {"textDocument": {"uri": main_uri}, "position": {"line": line, "character": col}},
        )
        self.assertEqual(defn["result"]["uri"], util_uri)
        self.assertEqual(defn["result"]["range"]["start"]["line"], 4)

        # Completion for `qu`
        comp = client.request(
            "textDocument/completion",
            {"textDocument": {"uri": main_uri}, "position": {"line": line, "character": col + 2}},
        )
        labels = [item["label"] for item in comp["result"]["items"]]
        self.assertIn("quad", labels)

        # Semantic tokens (non-empty and multiple of 5)
        sem = client.request(
            "textDocument/semanticTokens/full",
            {"textDocument": {"uri": main_uri}},
        )
        data = sem["result"]["data"]
        self.assertTrue(len(data) >= 5 and len(data) % 5 == 0, data)

        # Proof goal line-band mapping is accurate in Main.cinch even with Util.cinch open!
        g_line, g_col = find_pos(main_src, "by decide", 3)
        goal_resp = client.request(
            "cinch/proofGoal",
            {"textDocument": {"uri": main_uri}, "position": {"line": g_line, "character": g_col}},
        )
        goals = goal_resp["result"]["goals"]
        self.assertEqual(len(goals), 1, goals)
        self.assertEqual(goals[0]["range"]["start"]["line"], g_line)
        self.assertEqual(goals[0]["status"]["kind"], "proved")

        # didChange introduces a failing proof and updates diagnostics + goals live
        bad_main = main_src.replace("1 + 1 == 2", "1 + 1 == 3")
        n3 = client.did_change(main_uri, bad_main)
        self.assertTrue(len(n3["params"]["diagnostics"]) >= 1, n3)
        goal_bad = client.request(
            "cinch/proofGoal",
            {"textDocument": {"uri": main_uri}, "position": {"line": g_line, "character": g_col}},
        )
        self.assertEqual(goal_bad["result"]["goals"][0]["status"]["kind"], "failed")

        # didClose clears diagnostics
        closed = client.did_close(main_uri)
        self.assertEqual(closed["params"]["diagnostics"], [])

    def test_pluggable_or_else_tactic_and_direct_failing_proof_and_disproved(self):
        src = (
            "module Main where\n"
            "  macro tactic :: forall a. Syntax -> Code a\n"
            "  macro tactic source = Syntax.capture source\n"
            "  macro only-refl :: forall a. Code a\n"
            "  macro only-refl = tactic!(by refl)\n\n"
            "  proof pluggable-fallback :: (n :: Nat) -> (h :: n <= 100) -> n + 1 <= 101\n"
            "  proof pluggable-fallback n h = by only-refl <|> omega\n\n"
            "  proof bad-disproved :: 5 < 3\n"
            "  proof bad-disproved = by decide\n\n"
            "  proof bad-direct :: (a :: Nat) -> (b :: Nat) -> (h :: Eq a b) -> Eq b a\n"
            "  proof bad-direct a b h = h\n\n"
            "  main :: Int\n"
            "  main = 0\n"
        )
        client = self._start()
        client.initialize()
        uri = "file:///workspace/Main.cinch"
        note = client.did_open(uri, src)
        self.assertTrue(len(note["params"]["diagnostics"]) >= 1, note)

        all_resp = client.request("cinch/proofGoals", {"textDocument": {"uri": uri}})
        goals = all_resp["result"]["goals"]
        self.assertEqual(len(goals), 3, goals)

        # 1. Pluggable fallback `by only-refl <|> omega`
        g0 = goals[0]
        self.assertEqual(g0["declaration"], "pluggable-fallback")
        self.assertEqual(g0["status"]["kind"], "proved")
        self.assertEqual(g0["status"]["byTactic"], "omega")
        self.assertEqual(
            [(s["tactic"], s["outcome"]) for s in g0["steps"]],
            [("refl", "failed"), ("omega", "succeeded")],
        )

        # 2. Statically disproved `5 < 3`
        g1 = goals[1]
        self.assertEqual(g1["declaration"], "bad-disproved")
        self.assertEqual(g1["status"]["kind"], "failed")
        self.assertIn("disproved", g1["status"]["reason"])

        # 3. Direct failing proof term `h` (proves Eq a b, not Eq b a)
        g2 = goals[2]
        self.assertEqual(g2["declaration"], "bad-direct")
        self.assertEqual(g2["siteKind"], "proofFailure")
        self.assertEqual(g2["status"]["kind"], "failed")
        self.assertIn("Eq b a", g2["goal"])
        self.assertTrue(any(h["name"] == "h" for h in g2["hypotheses"]), g2["hypotheses"])

    def test_todo_proof_goals_hover_fin_and_warnings(self):
        src = (
            "module Main where\n"
            "  proof plain-todo :: (n :: Nat) -> (h :: n <= 10) -> n + 1 <= 100\n"
            "  proof plain-todo n h = by todo\n\n"
            "  proof reason-todo :: (a :: Nat) -> (b :: Nat) -> a + b == b + a\n"
            "  proof reason-todo a b = by todo \"handle carry later\"\n\n"
            "  make-fin :: (i :: Nat) -> (n :: Nat) -> Fin n\n"
            "  make-fin i n = Fin i (by todo \"caller guarantees i < n\")\n\n"
            "  direct-todo :: (i :: Nat) -> (n :: Nat) -> Fin n\n"
            "  direct-todo i n = Fin i (Proof.todo \"direct reason\")\n\n"
            "  main :: Int\n"
            "  main = 0\n"
        )
        client = self._start()
        client.initialize()
        uri = "file:///workspace/Main.cinch"
        note = client.did_open(uri, src)

        # Warning diagnostics (severity 2) emitted for all 4 surviving by todo obligations,
        # and zero error diagnostics (severity 1).
        diags = note["params"]["diagnostics"]
        self.assertEqual([d for d in diags if d["severity"] == 1], [], diags)
        warnings = [d for d in diags if d["severity"] == 2]
        self.assertEqual(len(warnings), 4, diags)
        self.assertTrue(all("unfinished proof (`by todo`)" in w["message"] for w in warnings), warnings)
        self.assertTrue(any("handle carry later" in w["message"] for w in warnings), warnings)
        self.assertTrue(any("caller guarantees i < n" in w["message"] for w in warnings), warnings)

        # Hover & cinch/proofGoal anywhere inside `by todo` (plain)
        for offset in (0, 2, 4, 6):
            line, col = find_pos(src, "= by todo", 2 + offset)
            hover = client.request(
                "textDocument/hover",
                {"textDocument": {"uri": uri}, "position": {"line": line, "character": col}},
            )
            md = hover["result"]["contents"]["value"]
            self.assertIn("**Unfinished proof (`by todo`)**", md, f"offset={offset}: {md}")
            self.assertIn("h : n <= 10", md)
            self.assertIn("⊢", md)

            goal_resp = client.request(
                "cinch/proofGoal",
                {"textDocument": {"uri": uri}, "position": {"line": line, "character": col}},
            )
            goals = goal_resp["result"]["goals"]
            self.assertEqual(len(goals), 1, goals)
            g = goals[0]
            self.assertEqual(g["declaration"], "plain-todo")
            self.assertEqual(g["siteKind"], "proofTodo")
            self.assertEqual(g["status"], {"kind": "todo", "reason": None})
            self.assertEqual(g["tactic"], "todo")
            self.assertTrue(any(h["name"] == "h" and h["status"] == "active" for h in g["hypotheses"]), g)

        # Hover & cinch/proofGoal anywhere inside `by todo "handle carry later"` (including inside string!)
        for offset in (0, 4, 10, 20, 27):
            line, col = find_pos(src, 'by todo "handle carry later"', offset)
            hover = client.request(
                "textDocument/hover",
                {"textDocument": {"uri": uri}, "position": {"line": line, "character": col}},
            )
            md = hover["result"]["contents"]["value"]
            self.assertIn("**Unfinished proof (`by todo`)** — handle carry later", md, f"offset={offset}: {md}")
            self.assertIn("⊢", md)

            goal_resp = client.request(
                "cinch/proofGoal",
                {"textDocument": {"uri": uri}, "position": {"line": line, "character": col}},
            )
            goals = goal_resp["result"]["goals"]
            self.assertEqual(len(goals), 1, goals)
            g = goals[0]
            self.assertEqual(g["declaration"], "reason-todo")
            self.assertEqual(g["siteKind"], "proofTodo")
            self.assertEqual(g["status"], {"kind": "todo", "reason": "handle carry later"})
            self.assertEqual(g["tactic"], 'todo "handle carry later"')

        # Executable `Fin` bound with `by todo "caller guarantees i < n"`
        line, col = find_pos(src, 'by todo "caller guarantees i < n"', 12)
        goal_resp = client.request(
            "cinch/proofGoal",
            {"textDocument": {"uri": uri}, "position": {"line": line, "character": col}},
        )
        goals = goal_resp["result"]["goals"]
        self.assertEqual(len(goals), 1, goals)
        g = goals[0]
        self.assertEqual(g["declaration"], "make-fin")
        self.assertEqual(g["siteKind"], "proofTodo")
        self.assertEqual(g["status"], {"kind": "todo", "reason": "caller guarantees i < n"})
        self.assertEqual(g["goal"], "i < n")

        # Direct `Proof.todo "direct reason"` inside `Fin`
        for offset in (0, 7, 15):
            line, col = find_pos(src, 'Proof.todo "direct reason"', offset)
            goal_resp = client.request(
                "cinch/proofGoal",
                {"textDocument": {"uri": uri}, "position": {"line": line, "character": col}},
            )
            goals = goal_resp["result"]["goals"]
            self.assertEqual(len(goals), 1, f"offset={offset}: {goals}")
            self.assertEqual(goals[0]["declaration"], "direct-todo")
            self.assertEqual(goals[0]["siteKind"], "proofTodo")
            self.assertEqual(goals[0]["status"], {"kind": "todo", "reason": "direct reason"})
            self.assertEqual(goals[0]["goal"], "i < n")

    def test_mixed_proof_goals_list_in_source_order(self):
        src = (
            "module Main where\n"
            "  proof g1-proved :: 1 + 1 == 2\n"
            "  proof g1-proved = by decide\n\n"
            "  proof g2-todo-plain :: (n :: Nat) -> n + 0 == n\n"
            "  proof g2-todo-plain n = by todo\n\n"
            "  proof g3-todo-reason :: (n :: Nat) -> n < n + 2\n"
            "  proof g3-todo-reason n = by todo \"later\"\n\n"
            "  g4-failed :: (i :: Nat) -> (n :: Nat) -> Fin n\n"
            "  g4-failed i n = Fin i (by omega)\n\n"
            "  g5-hole :: (i :: Nat) -> (n :: Nat) -> Fin n\n"
            "  g5-hole i n = Fin i _\n\n"
            "  main :: Int\n"
            "  main = 0\n"
        )
        client = self._start()
        client.initialize()
        uri = "file:///workspace/Main.cinch"
        client.did_open(uri, src)

        all_resp = client.request("cinch/proofGoals", {"textDocument": {"uri": uri}})
        goals = all_resp["result"]["goals"]
        self.assertEqual(len(goals), 5, goals)
        self.assertEqual(
            [(g["declaration"], g["status"]["kind"]) for g in goals],
            [
                ("g1-proved", "proved"),
                ("g2-todo-plain", "todo"),
                ("g3-todo-reason", "todo"),
                ("g4-failed", "failed"),
                ("g5-hole", "hole"),
            ],
        )
        self.assertIsNone(goals[1]["status"]["reason"])
        self.assertEqual(goals[2]["status"]["reason"], "later")

    def test_or_else_omega_fallback_to_todo(self):
        src = (
            "module Main where\n"
            "  proof ok-fallback :: (n :: Nat) -> (h :: n <= 10) -> n + 1 <= 11\n"
            "  proof ok-fallback n h = by omega <|> todo \"never reached\"\n\n"
            "  proof caught-fallback :: (i :: Nat) -> (n :: Nat) -> i < n\n"
            "  proof caught-fallback i n = by omega <|> todo \"need stronger invariant\"\n\n"
            "  main :: Int\n"
            "  main = 0\n"
        )
        client = self._start()
        client.initialize()
        uri = "file:///workspace/Main.cinch"
        note = client.did_open(uri, src)

        # Only ONE warning (for caught-fallback); ok-fallback proved via omega emits NO warning!
        diags = note["params"]["diagnostics"]
        self.assertEqual([d for d in diags if d["severity"] == 1], [], diags)
        warnings = [d for d in diags if d["severity"] == 2]
        self.assertEqual(len(warnings), 1, diags)
        self.assertIn("need stronger invariant", warnings[0]["message"])

        all_resp = client.request("cinch/proofGoals", {"textDocument": {"uri": uri}})
        goals = all_resp["result"]["goals"]
        self.assertEqual(len(goals), 2, goals)

        # 1. `omega` succeeds -> proved, no todo!
        g0 = goals[0]
        self.assertEqual(g0["declaration"], "ok-fallback")
        self.assertEqual(g0["siteKind"], "tactic")
        self.assertEqual(g0["status"]["kind"], "proved")
        self.assertEqual(g0["status"]["byTactic"], "omega")
        self.assertEqual(
            [(s["tactic"], s["outcome"]) for s in g0["steps"]],
            [("omega", "succeeded"), ('todo "never reached"', "skipped")],
        )

        # 2. `omega` fails and `todo` catches -> unified GoalTodo with per-step trace!
        g1 = goals[1]
        self.assertEqual(g1["declaration"], "caught-fallback")
        self.assertEqual(g1["siteKind"], "tactic")
        self.assertEqual(g1["status"], {"kind": "todo", "reason": "need stronger invariant"})
        self.assertEqual(
            [(s["tactic"], s["outcome"]) for s in g1["steps"]],
            [("omega", "failed"), ("todo", "succeeded")],
        )
        self.assertEqual(g1["steps"][1]["detail"], "need stronger invariant")

        # Hover anywhere in `by omega <|> todo "need stronger invariant"` shows badge + trace
        for offset in (0, 5, 14, 24):
            line, col = find_pos(src, 'by omega <|> todo "need stronger invariant"', offset)
            hover = client.request(
                "textDocument/hover",
                {"textDocument": {"uri": uri}, "position": {"line": line, "character": col}},
            )
            md = hover["result"]["contents"]["value"]
            self.assertIn("**Unfinished proof (`by todo`)** — need stronger invariant", md, f"offset={offset}: {md}")
            self.assertIn("Tactic trace", md)
            self.assertIn("`omega`: ✗ failed", md)
            self.assertIn("`todo`: ✓ succeeded", md)

    def test_todo_with_stale_hypothesis_and_deny_warnings(self):
        src = (
            "module Main where\n"
            "  stale-todo :: forall region. Mut region Nat -> Option (Fin 5)\n"
            "  stale-todo m = case decide (copyOut m < 5) of\n"
            "    Yes bound -> let u = refSet m 9 in Some (Fin (copyOut m) (by todo \"re-prove after mutation\"))\n"
            "    No _ -> None\n\n"
            "  main :: Int\n"
            "  main = 0\n"
        )
        client = self._start()
        client.initialize()
        uri = "file:///workspace/Main.cinch"
        client.did_open(uri, src)

        line, col = find_pos(src, 'by todo "re-prove after mutation"', 4)
        goal_resp = client.request(
            "cinch/proofGoal",
            {"textDocument": {"uri": uri}, "position": {"line": line, "character": col}},
        )
        g = goal_resp["result"]["goals"][0]
        self.assertEqual(g["status"], {"kind": "todo", "reason": "re-prove after mutation"})
        invalidated = [h for h in g["hypotheses"] if h["status"] == "invalidated"]
        self.assertTrue(len(invalidated) >= 1, g["hypotheses"])
        self.assertIn("stale evidence", invalidated[0]["invalidationDetail"])

        # Under #[deny-warnings], by todo emits an error (severity 1) and NO duplicate warning (severity 2)
        denied_src = (
            "#[deny-warnings]\n"
            "module Main where\n"
            "  proof p :: 1 + 1 == 2\n"
            "  proof p = by todo \"denied\"\n\n"
            "  main :: Int\n"
            "  main = 0\n"
        )
        note2 = client.did_change(uri, denied_src)
        diags2 = note2["params"]["diagnostics"]
        self.assertEqual(len([d for d in diags2 if d["severity"] == 1]), 1, diags2)
        self.assertEqual(len([d for d in diags2 if d["severity"] == 2]), 0, diags2)


if __name__ == "__main__":
    unittest.main()

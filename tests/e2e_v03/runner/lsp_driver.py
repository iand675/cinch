"""JSON-RPC over stdio driver for `cinch lsp`."""

from __future__ import annotations

import copy
import json
import os
import queue
import signal
import subprocess
import threading
import time
import urllib.parse
from dataclasses import dataclass, field
from pathlib import Path
from typing import Any, Callable, Optional

_NOTIFICATION_METHODS = frozenset(
    {
        "initialized",
        "exit",
        "$/cancelRequest",
        "textDocument/didOpen",
        "textDocument/didChange",
        "textDocument/didClose",
        "textDocument/didSave",
        "workspace/didChangeConfiguration",
        "workspace/didChangeWatchedFiles",
    }
)


class LspPrematureEofError(RuntimeError):
    """Raised when the LSP server closes stdout before sending expected data."""


@dataclass
class LspSessionResult:
    exit_code: int
    stderr: str
    timed_out: bool
    duration_ms: float
    responses: dict[Any, dict[str, Any]] = field(default_factory=dict)
    ordered_responses: list[dict[str, Any]] = field(default_factory=list)
    request_results: list[dict[str, Any]] = field(default_factory=list)
    notifications: list[dict[str, Any]] = field(default_factory=list)
    diagnostics_by_uri: dict[str, list[dict[str, Any]]] = field(default_factory=dict)
    initialize_response: Optional[dict[str, Any]] = None
    error: Optional[str] = None


def normalize_uri(uri: str) -> str:
    """Normalize file:// URIs and macOS /var vs /private/var symlinks."""
    if not uri:
        return ""
    if uri.startswith("file://"):
        parsed = urllib.parse.urlparse(uri)
        path = urllib.parse.unquote(parsed.path)
    else:
        path = urllib.parse.unquote(uri)
    if os.path.isabs(path):
        return os.path.realpath(path)
    return path


def encode_message(obj: dict[str, Any]) -> bytes:
    """Encode a JSON-RPC message with LSP Content-Length framing."""
    body = json.dumps(obj, separators=(",", ":")).encode("utf-8")
    header = f"Content-Length: {len(body)}\r\n\r\n".encode("ascii")
    return header + body


def _read_exact(stream: Any, n: int) -> Optional[bytes]:
    chunks: list[bytes] = []
    remaining = n
    while remaining > 0:
        chunk = stream.read(remaining)
        if not chunk:
            return None
        chunks.append(chunk)
        remaining -= len(chunk)
    return b"".join(chunks)


def _stdout_reader_worker(stream: Any, out_q: "queue.Queue[tuple[str, Any]]") -> None:
    try:
        while True:
            content_length: Optional[int] = None
            while True:
                line = stream.readline()
                if not line:
                    out_q.put(("eof", None))
                    return
                if line in (b"\r\n", b"\n"):
                    break
                decoded = line.decode("ascii", errors="replace").strip()
                if ":" in decoded:
                    name, value = decoded.split(":", 1)
                    if name.strip().lower() == "content-length":
                        try:
                            content_length = int(value.strip())
                        except ValueError:
                            content_length = None
            if content_length is None or content_length < 0:
                out_q.put(("err", RuntimeError("LSP frame missing valid Content-Length")))
                return
            body = _read_exact(stream, content_length)
            if body is None:
                out_q.put(("eof", None))
                return
            obj = json.loads(body.decode("utf-8"))
            out_q.put(("msg", obj))
    except Exception as exc:  # pragma: no cover - defensive transport handling
        out_q.put(("err", exc))


def _stderr_reader_worker(stream: Any, chunks: list[bytes]) -> None:
    try:
        while True:
            data = stream.read(4096)
            if not data:
                break
            chunks.append(data)
    except Exception:
        pass


class LspClient:
    """Synchronous stateful client over an async-demuxed LSP subprocess."""

    def __init__(self, proc: subprocess.Popen[bytes]) -> None:
        self.proc = proc
        self._next_id = 1
        self._msg_queue: "queue.Queue[tuple[str, Any]]" = queue.Queue()
        self._stderr_chunks: list[bytes] = []
        self.responses: dict[Any, dict[str, Any]] = {}
        self.ordered_responses: list[dict[str, Any]] = []
        self.notifications: list[dict[str, Any]] = []
        self.diagnostics_by_uri: dict[str, list[dict[str, Any]]] = {}
        self.initialize_response: Optional[dict[str, Any]] = None
        self._eof = False

        assert proc.stdout is not None
        assert proc.stderr is not None
        self._reader_thread = threading.Thread(
            target=_stdout_reader_worker,
            args=(proc.stdout, self._msg_queue),
            daemon=True,
        )
        self._stderr_thread = threading.Thread(
            target=_stderr_reader_worker,
            args=(proc.stderr, self._stderr_chunks),
            daemon=True,
        )
        self._reader_thread.start()
        self._stderr_thread.start()

    def _send_raw(self, payload: dict[str, Any]) -> None:
        assert self.proc.stdin is not None
        data = encode_message(payload)
        self.proc.stdin.write(data)
        self.proc.stdin.flush()

    def _handle_message(self, msg: dict[str, Any]) -> None:
        if "method" in msg and "id" in msg:
            # Server-to-client request: acknowledge so server never blocks.
            reply = {"jsonrpc": "2.0", "id": msg["id"], "result": None}
            try:
                self._send_raw(reply)
            except OSError:
                pass
            return

        if "id" in msg:
            self.responses[msg["id"]] = msg
            self.ordered_responses.append(msg)
            return

        if "method" in msg:
            self.notifications.append(msg)
            if msg["method"] == "textDocument/publishDiagnostics":
                params = msg.get("params")
                if isinstance(params, dict):
                    nuri = normalize_uri(str(params.get("uri", "")))
                    diags = params.get("diagnostics", [])
                    if isinstance(diags, list):
                        self.diagnostics_by_uri[nuri] = list(diags)

    def drain_pending(self) -> None:
        """Process all messages currently queued from stdout without blocking."""
        while True:
            try:
                kind, payload = self._msg_queue.get_nowait()
            except queue.Empty:
                break
            if kind == "msg":
                if isinstance(payload, dict):
                    self._handle_message(payload)
            elif kind == "eof":
                self._eof = True
            elif kind == "err":
                raise RuntimeError(f"LSP transport error: {payload}")

    def _pump_until(
        self, predicate: Callable[[], bool], timeout_sec: float
    ) -> bool:
        deadline = time.monotonic() + timeout_sec
        while not predicate():
            if self._eof:
                raise LspPrematureEofError("LSP server closed stdout unexpectedly")
            remaining = deadline - time.monotonic()
            if remaining <= 0:
                return False
            try:
                kind, payload = self._msg_queue.get(timeout=min(remaining, 0.25))
            except queue.Empty:
                continue
            if kind == "msg":
                if isinstance(payload, dict):
                    self._handle_message(payload)
            elif kind == "eof":
                self._eof = True
                if predicate():
                    return True
                raise LspPrematureEofError("LSP server closed stdout unexpectedly")
            elif kind == "err":
                raise RuntimeError(f"LSP transport error: {payload}")
        return True

    def send_notification(
        self, method: str, params: Optional[dict[str, Any]] = None
    ) -> None:
        msg: dict[str, Any] = {"jsonrpc": "2.0", "method": method}
        if params is not None:
            msg["params"] = params
        self._send_raw(msg)

    def send_request(
        self,
        method: str,
        params: Optional[Any] = None,
        *,
        req_id: Optional[Any] = None,
        timeout_sec: float = 10.0,
    ) -> dict[str, Any]:
        if req_id is None:
            req_id = self._next_id
            self._next_id += 1
        elif isinstance(req_id, int) and req_id >= self._next_id:
            self._next_id = req_id + 1

        msg: dict[str, Any] = {"jsonrpc": "2.0", "id": req_id, "method": method}
        if params is not None:
            msg["params"] = params
        self._send_raw(msg)

        try:
            ok = self._pump_until(lambda: req_id in self.responses, timeout_sec)
        except LspPrematureEofError as exc:
            raise LspPrematureEofError(
                f"LSP server closed stdout while waiting for response to {method!r} (id={req_id!r})"
            ) from exc
        if not ok:
            raise TimeoutError(
                f"Timed out waiting {timeout_sec}s for LSP response to {method!r} (id={req_id!r})"
            )
        resp = self.responses[req_id]
        if method == "initialize" and self.initialize_response is None:
            self.initialize_response = resp
        return resp

    def wait_for_notification(
        self,
        method: str,
        *,
        uri: Optional[str] = None,
        timeout_sec: float = 5.0,
        start_idx: int = 0,
    ) -> dict[str, Any]:
        target_uri = normalize_uri(uri) if uri else None

        def _find() -> Optional[dict[str, Any]]:
            for n in self.notifications[start_idx:]:
                if n.get("method") != method:
                    continue
                if target_uri is not None:
                    params = n.get("params")
                    nuri = (
                        normalize_uri(str(params.get("uri", "")))
                        if isinstance(params, dict)
                        else ""
                    )
                    if nuri != target_uri:
                        continue
                return n
            return None

        try:
            ok = self._pump_until(lambda: _find() is not None, timeout_sec)
        except LspPrematureEofError as exc:
            raise LspPrematureEofError(
                f"LSP server closed stdout while waiting for LSP notification {method!r}"
                + (f" uri={uri!r}" if uri else "")
            ) from exc
        if not ok:
            raise TimeoutError(
                f"Timed out waiting {timeout_sec}s for LSP notification {method!r}"
                + (f" uri={uri!r}" if uri else "")
            )
        found = _find()
        assert found is not None
        return found

    def stderr_text(self) -> str:
        self._stderr_thread.join(timeout=1.0)
        return b"".join(self._stderr_chunks).decode("utf-8", errors="replace")


def run_lsp_session(
    *,
    cinch: str,
    ws: str,
    env: dict[str, str],
    requests: list[dict[str, Any]],
    timeout_sec: float = 30.0,
) -> LspSessionResult:
    """Spawn `cinch lsp`, drive JSON-RPC requests/notifications, and collect outputs."""
    start = time.monotonic()
    proc = subprocess.Popen(
        [cinch, "lsp"],
        cwd=ws,
        env=env,
        stdin=subprocess.PIPE,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        start_new_session=True,
    )
    client = LspClient(proc)
    request_results: list[dict[str, Any]] = []
    timed_out = False
    sent_shutdown = False
    sent_exit = False
    lsp_error: Optional[str] = None
    exit_code = -1

    def _remaining_timeout(step_timeout: Optional[float] = None) -> float:
        elapsed = time.monotonic() - start
        rem = max(0.1, timeout_sec - elapsed)
        if step_timeout is not None:
            return min(rem, float(step_timeout))
        return rem

    def _close_and_wait_exit() -> tuple[int, bool]:
        try:
            if proc.stdin and not proc.stdin.closed:
                proc.stdin.close()
        except OSError:
            pass
        try:
            return proc.wait(timeout=_remaining_timeout(5.0)), False
        except subprocess.TimeoutExpired:
            return -9, True

    try:
        for step_idx, raw_req in enumerate(requests):
            if time.monotonic() - start >= timeout_sec:
                timed_out = True
                break

            req = copy.deepcopy(raw_req)
            if "wait_for" in req:
                method = str(req["wait_for"])
                uri = req.get("uri")
                if isinstance(uri, str) and not uri.startswith("file://") and not os.path.isabs(uri):
                    uri = str(Path(ws) / uri)
                step_t = _remaining_timeout(req.get("timeout_sec", 15.0))
                start_idx = int(req.get("from_index", 0))
                client.wait_for_notification(
                    method, uri=uri, timeout_sec=step_t, start_idx=start_idx
                )
                continue

            method = req.get("method")
            if not isinstance(method, str) or not method:
                raise ValueError(f"LSP step {step_idx} missing 'method' or 'wait_for'")

            params = req.get("params")
            if method == "initialize":
                if params is None:
                    params = {}
                if isinstance(params, dict):
                    params.setdefault("processId", os.getpid())
                    params.setdefault("rootUri", Path(ws).as_uri())
                    params.setdefault("capabilities", {})

            is_explicit_notif = bool(req.get("notification", False))
            has_id = "id" in req
            is_notification = is_explicit_notif or (
                not has_id and method in _NOTIFICATION_METHODS
            )

            if is_notification:
                wait_diag = bool(req.get("wait_diagnostics", False))
                client.drain_pending()
                diag_start_idx = len(client.notifications)
                client.send_notification(method, params)
                if method == "exit":
                    sent_exit = True
                if wait_diag:
                    doc_uri = None
                    if isinstance(params, dict):
                        td = params.get("textDocument")
                        if isinstance(td, dict):
                            doc_uri = td.get("uri")
                    client.wait_for_notification(
                        "textDocument/publishDiagnostics",
                        uri=doc_uri,
                        timeout_sec=_remaining_timeout(req.get("timeout_sec", 15.0)),
                        start_idx=diag_start_idx,
                    )
            else:
                req_id = req.get("id")
                resp = client.send_request(
                    method,
                    params,
                    req_id=req_id,
                    timeout_sec=_remaining_timeout(req.get("timeout_sec", 15.0)),
                )
                if method == "shutdown":
                    sent_shutdown = True
                request_results.append(
                    {
                        "step": step_idx,
                        "method": method,
                        "id": resp.get("id"),
                        "response": resp,
                    }
                )

        if not timed_out and not sent_shutdown:
            try:
                client.send_request(
                    "shutdown",
                    None,
                    timeout_sec=_remaining_timeout(5.0),
                )
            except TimeoutError:
                timed_out = True
            except LspPrematureEofError as exc:
                lsp_error = str(exc)
            except OSError as exc:
                lsp_error = f"LSP I/O error during shutdown: {exc}"

        if not timed_out and not sent_exit and lsp_error is None:
            try:
                client.send_notification("exit", None)
            except OSError:
                pass

        if not timed_out:
            exit_code, wait_timed_out = _close_and_wait_exit()
            if wait_timed_out:
                timed_out = True
        else:
            exit_code = -9

    except TimeoutError:
        timed_out = True
        exit_code = -9
    except (LspPrematureEofError, RuntimeError, OSError) as exc:
        lsp_error = str(exc)
        exit_code, wait_timed_out = _close_and_wait_exit()
        if wait_timed_out:
            timed_out = True
    finally:
        if proc.poll() is None:
            try:
                os.killpg(proc.pid, signal.SIGKILL)
            except ProcessLookupError:
                pass
            try:
                proc.wait(timeout=2.0)
            except subprocess.TimeoutExpired:
                pass

    duration_ms = (time.monotonic() - start) * 1000.0
    return LspSessionResult(
        exit_code=exit_code,
        stderr=client.stderr_text(),
        timed_out=timed_out,
        duration_ms=duration_ms,
        responses=client.responses,
        ordered_responses=client.ordered_responses,
        request_results=request_results,
        notifications=client.notifications,
        diagnostics_by_uri=client.diagnostics_by_uri,
        initialize_response=client.initialize_response,
        error=lsp_error,
    )

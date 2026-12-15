"""Assertions engine (exit codes, regex, JSONPath, SARIF 2.1.0, LSP, files)."""

from __future__ import annotations

import json
import os
import re
from pathlib import Path
from typing import Any, Optional

from .exec_driver import ExecResult, expand_placeholders
from .lsp_driver import normalize_uri
from .schema import TestCase, is_safe_relpath


class JsonPathError(ValueError):
    """Raised when a JSONPath expression cannot be parsed."""


def _parse_literal(token: str) -> Any:
    s = token.strip()
    if (s.startswith("'") and s.endswith("'")) or (
        s.startswith('"') and s.endswith('"')
    ):
        return s[1:-1]
    if s == "true":
        return True
    if s == "false":
        return False
    if s == "null":
        return None
    try:
        return int(s)
    except ValueError:
        pass
    try:
        return float(s)
    except ValueError:
        return s


def _tokenize_jsonpath(expr: str) -> list[tuple[str, Any]]:
    s = expr.strip()
    if not s:
        raise JsonPathError("Empty JSONPath expression")
    if s.startswith("$"):
        pos = 1
    else:
        pos = 0

    tokens: list[tuple[str, Any]] = []
    n = len(s)
    while pos < n:
        if s.startswith("..", pos):
            pos += 2
            if pos < n and s[pos] == "[":
                # ..['field']
                end = s.find("]", pos)
                if end == -1:
                    raise JsonPathError(f"Unclosed bracket in {expr!r}")
                inner = s[pos + 1 : end].strip()
                if (inner.startswith("'") and inner.endswith("'")) or (
                    inner.startswith('"') and inner.endswith('"')
                ):
                    tokens.append(("rec_field", inner[1:-1]))
                else:
                    raise JsonPathError(f"Unsupported recursive bracket {inner!r}")
                pos = end + 1
            else:
                m = re.match(r"[A-Za-z0-9_$-]+", s[pos:])
                if not m:
                    raise JsonPathError(f"Expected field after '..' in {expr!r}")
                tokens.append(("rec_field", m.group(0)))
                pos += len(m.group(0))
            continue

        if s[pos] == ".":
            pos += 1
            if pos < n and s[pos] == "*":
                tokens.append(("wildcard", None))
                pos += 1
            else:
                m = re.match(r"[A-Za-z0-9_$-]+", s[pos:])
                if not m:
                    raise JsonPathError(
                        f"Expected field name after '.' at {pos} in {expr!r}"
                    )
                tokens.append(("field", m.group(0)))
                pos += len(m.group(0))
            continue

        if s[pos] == "[":
            # Find matching ']' respecting quotes
            quote: Optional[str] = None
            depth = 0
            end = -1
            for i in range(pos, n):
                ch = s[i]
                if quote is not None:
                    if ch == quote and (i == 0 or s[i - 1] != "\\"):
                        quote = None
                else:
                    if ch in ("'", '"'):
                        quote = ch
                    elif ch == "[":
                        depth += 1
                    elif ch == "]":
                        depth -= 1
                        if depth == 0:
                            end = i
                            break
            if end == -1:
                raise JsonPathError(f"Unclosed '[' at {pos} in {expr!r}")
            inner = s[pos + 1 : end].strip()
            pos = end + 1

            if inner == "*":
                tokens.append(("wildcard", None))
            elif inner.startswith("?(") and inner.endswith(")"):
                tokens.append(("filter", inner[2:-1].strip()))
            elif (inner.startswith("'") and inner.endswith("'")) or (
                inner.startswith('"') and inner.endswith('"')
            ):
                tokens.append(("field", inner[1:-1]))
            else:
                try:
                    idx = int(inner)
                except ValueError as exc:
                    raise JsonPathError(
                        f"Unsupported bracket selector [{inner}] in {expr!r}"
                    ) from exc
                tokens.append(("index", idx))
            continue

        # Bare leading field name when '$' was omitted
        if pos == 0:
            m = re.match(r"[A-Za-z0-9_$-]+", s)
            if m:
                tokens.append(("field", m.group(0)))
                pos += len(m.group(0))
                continue

        raise JsonPathError(f"Unexpected character {s[pos]!r} at {pos} in {expr!r}")

    return tokens


def _json_equal(a: Any, b: Any) -> bool:
    """Compare two JSON values strictly without Python's bool == int/float coercion."""
    if type(a) is bool or type(b) is bool:
        return type(a) is type(b) and a == b
    if isinstance(a, list) and isinstance(b, list):
        return len(a) == len(b) and all(_json_equal(x, y) for x, y in zip(a, b))
    if isinstance(a, dict) and isinstance(b, dict):
        if a.keys() != b.keys():
            return False
        return all(_json_equal(a[k], b[k]) for k in a)
    if isinstance(a, (int, float)) and isinstance(b, (int, float)):
        return a == b
    return type(a) is type(b) and a == b


def _match_filter(item: Any, pred: str) -> bool:
    if not isinstance(item, dict):
        return False
    m = re.match(r"^@\.([A-Za-z0-9_$-]+)\s*(==|!=)\s*(.+)$", pred)
    if m:
        key, op, raw_val = m.group(1), m.group(2), m.group(3)
        if key not in item:
            return False
        expected = _parse_literal(raw_val)
        actual = item[key]
        eq = _json_equal(actual, expected)
        return eq if op == "==" else not eq
    m_exists = re.match(r"^@\.([A-Za-z0-9_$-]+)$", pred)
    if m_exists:
        key = m_exists.group(1)
        return bool(item.get(key))
    raise JsonPathError(f"Unsupported filter predicate {pred!r}")


def _iter_recursive_descendants(node: Any) -> list[Any]:
    out = [node]
    if isinstance(node, dict):
        for v in node.values():
            out.extend(_iter_recursive_descendants(v))
    elif isinstance(node, list):
        for v in node:
            out.extend(_iter_recursive_descendants(v))
    return out


def query_jsonpath(doc: Any, expr: str) -> list[Any]:
    """Evaluate a zero-dependency JSONPath query and return matching values."""
    tokens = _tokenize_jsonpath(expr)
    current: list[Any] = [doc]

    for kind, arg in tokens:
        nxt: list[Any] = []
        if kind == "field":
            for node in current:
                if isinstance(node, dict) and arg in node:
                    nxt.append(node[arg])
                elif arg == "length" and isinstance(node, (list, dict, str)):
                    nxt.append(len(node))
        elif kind == "rec_field":
            for node in current:
                for desc in _iter_recursive_descendants(node):
                    if isinstance(desc, dict) and arg in desc:
                        nxt.append(desc[arg])
        elif kind == "index":
            for node in current:
                if isinstance(node, list):
                    try:
                        nxt.append(node[arg])
                    except IndexError:
                        pass
        elif kind == "wildcard":
            for node in current:
                if isinstance(node, list):
                    nxt.extend(node)
                elif isinstance(node, dict):
                    nxt.extend(node.values())
        elif kind == "filter":
            for node in current:
                if isinstance(node, list):
                    for item in node:
                        if _match_filter(item, arg):
                            nxt.append(item)
                elif isinstance(node, dict):
                    for item in node.values():
                        if _match_filter(item, arg):
                            nxt.append(item)
        current = nxt

    return current


def _type_name(val: Any) -> str:
    if val is None:
        return "null"
    if isinstance(val, bool):
        return "bool"
    if isinstance(val, int):
        return "int"
    if isinstance(val, float):
        return "float"
    if isinstance(val, str):
        return "str"
    if isinstance(val, list):
        return "list"
    if isinstance(val, dict):
        return "dict"
    return type(val).__name__


def evaluate_json_check(doc: Any, check: dict[str, Any], label: str) -> list[str]:
    """Evaluate a single JSONPath assertion dict against a parsed JSON document."""
    failures: list[str] = []
    path = check["path"]
    try:
        tokens = _tokenize_jsonpath(path)
        matches = query_jsonpath(doc, path)
    except JsonPathError as exc:
        return [f"{label}: invalid JSONPath {path!r}: {exc}"]

    is_multi_match = any(
        kind in ("wildcard", "filter", "rec_field") for kind, _ in tokens
    )

    want_exists = check.get("exists")
    if want_exists is False:
        if matches:
            failures.append(
                f"{label}: expected {path} not to exist, got {matches!r}"
            )
        return failures

    has_length_pred = any(
        k in check for k in ("length", "min_length", "max_length")
    )
    has_value_pred = any(
        k in check
        for k in (
            "equals",
            "not_equals",
            "contains",
            "not_contains",
            "regex",
            "gt",
            "gte",
            "lt",
            "lte",
            "type",
        )
    )
    if want_exists is None and not has_length_pred and not has_value_pred:
        want_exists = True

    if not matches:
        allow_empty_multi_length = (
            is_multi_match
            and has_length_pred
            and not has_value_pred
            and want_exists is not True
        )
        if not allow_empty_multi_length:
            failures.append(f"{label}: JSONPath {path} matched nothing")
            return failures

    if matches:
        val = matches[0]

        if "type" in check:
            expected_type = check["type"]
            if _type_name(val) != expected_type:
                failures.append(
                    f"{label}: {path} expected type {expected_type}, got {_type_name(val)} ({val!r})"
                )

        if "equals" in check:
            expected_val = check["equals"]
            if not any(_json_equal(m, expected_val) for m in matches):
                failures.append(
                    f"{label}: {path} expected equals {expected_val!r}, got {matches!r}"
                )

        if "not_equals" in check:
            unexpected_val = check["not_equals"]
            if any(_json_equal(m, unexpected_val) for m in matches):
                failures.append(
                    f"{label}: {path} expected not_equals {unexpected_val!r}, got {matches!r}"
                )

        if "contains" in check:
            needle = check["contains"]
            matched = False
            for m in matches:
                if isinstance(m, str) and isinstance(needle, str) and needle in m:
                    matched = True
                    break
                if isinstance(m, list) and any(_json_equal(elem, needle) for elem in m):
                    matched = True
                    break
                if isinstance(m, dict) and needle in m:
                    matched = True
                    break
                if _json_equal(m, needle):
                    matched = True
                    break
            if not matched:
                failures.append(
                    f"{label}: {path} expected to contain {needle!r}, got {matches!r}"
                )

        if "not_contains" in check:
            needle = check["not_contains"]
            for m in matches:
                if (
                    (isinstance(m, str) and isinstance(needle, str) and needle in m)
                    or (
                        isinstance(m, list)
                        and any(_json_equal(elem, needle) for elem in m)
                    )
                    or (isinstance(m, dict) and needle in m)
                    or _json_equal(m, needle)
                ):
                    failures.append(
                        f"{label}: {path} expected NOT to contain {needle!r}, got {matches!r}"
                    )
                    break

        if "regex" in check:
            pat = check["regex"]
            if not any(
                isinstance(m, str) and re.search(pat, m, re.MULTILINE) for m in matches
            ):
                failures.append(
                    f"{label}: {path} expected regex {pat!r} to match {matches!r}"
                )

    if has_length_pred:
        # For wildcard/filter/recursive paths, measure number of matches; for single-node paths, measure container length.
        if is_multi_match:
            target_len = len(matches)
        elif len(matches) == 1 and isinstance(matches[0], (list, dict, str)):
            target_len = len(matches[0])
        else:
            target_len = len(matches)
        if "length" in check and target_len != check["length"]:
            failures.append(
                f"{label}: {path} expected length {check['length']}, got {target_len}"
            )
        if "min_length" in check and target_len < check["min_length"]:
            failures.append(
                f"{label}: {path} expected min_length {check['min_length']}, got {target_len}"
            )
        if "max_length" in check and target_len > check["max_length"]:
            failures.append(
                f"{label}: {path} expected max_length {check['max_length']}, got {target_len}"
            )

    if matches:
        val = matches[0]
        for cmp_key, op_fn in (
            ("gt", lambda a, b: a > b),
            ("gte", lambda a, b: a >= b),
            ("lt", lambda a, b: a < b),
            ("lte", lambda a, b: a <= b),
        ):
            if cmp_key in check:
                bound = check[cmp_key]
                if not isinstance(val, (int, float)) or isinstance(val, bool) or not op_fn(val, bound):
                    failures.append(
                        f"{label}: {path} expected {cmp_key} {bound!r}, got {val!r}"
                    )

    return failures


def _normalize_json_checks(raw_checks: Any) -> list[dict[str, Any]]:
    if isinstance(raw_checks, dict):
        return [{"path": k, "equals": v} for k, v in raw_checks.items()]
    if isinstance(raw_checks, list):
        return list(raw_checks)
    return []


def _read_ws_file_safely(ws: str, rel_path: str) -> tuple[Optional[Path], Optional[str]]:
    if not is_safe_relpath(rel_path):
        return None, f"unsafe relative path {rel_path!r}"
    ws_root = os.path.realpath(ws)
    target = Path(ws_root) / rel_path
    resolved = os.path.realpath(target)
    if resolved != ws_root and not resolved.startswith(ws_root + os.sep):
        return None, f"path {rel_path!r} escapes workspace"
    return target, None


def _check_exit_code(case: TestCase, result: ExecResult) -> list[str]:
    expect = case.expect
    if "exit_code" in expect:
        spec = expect["exit_code"]
    elif case.kind.endswith("_fail"):
        spec = "nonzero"
    else:
        spec = 0

    actual = result.exit_code
    if spec == "nonzero":
        if actual == 0:
            return [f"expected nonzero exit_code, got 0"]
        return []
    if spec == "zero":
        if actual != 0:
            return [f"expected exit_code 0, got {actual}"]
        return []
    if isinstance(spec, list):
        if actual not in spec:
            return [f"expected exit_code in {spec}, got {actual}"]
        return []
    if actual != spec:
        return [f"expected exit_code {spec}, got {actual}"]
    return []


def _check_text_expectations(expect: dict[str, Any], result: ExecResult) -> list[str]:
    failures: list[str] = []
    combined = (
        f"{result.stdout}\n{result.stderr}"
        if result.stdout and result.stderr
        else (result.stdout or result.stderr)
    )

    streams = (
        ("stdout", result.stdout),
        ("stderr", result.stderr),
        ("output", combined),
    )
    for prefix, text in streams:
        for needle in expect.get(f"{prefix}_contains", []):
            if needle not in text:
                failures.append(f"{prefix} missing substring {needle!r}")
        for needle in expect.get(f"{prefix}_not_contains", []):
            if needle in text:
                failures.append(f"{prefix} unexpectedly contained {needle!r}")
        for pat in expect.get(f"{prefix}_regex", []):
            if not re.search(pat, text, re.MULTILINE):
                failures.append(f"{prefix} did not match regex {pat!r}")
    return failures


def _collect_diagnostic_corpus(result: ExecResult) -> list[str]:
    corpus: list[str] = []
    if result.stdout:
        corpus.append(result.stdout)
    if result.stderr:
        corpus.append(result.stderr)

    if result.lsp_result is not None:
        for diags in result.lsp_result.diagnostics_by_uri.values():
            for d in diags:
                if isinstance(d, dict):
                    if d.get("code") is not None:
                        corpus.append(str(d["code"]))
                    if d.get("message"):
                        corpus.append(str(d["message"]))
        for notif in result.lsp_result.notifications:
            if notif.get("method") == "textDocument/publishDiagnostics":
                params = notif.get("params") or {}
                for d in params.get("diagnostics", []):
                    if isinstance(d, dict):
                        if d.get("code") is not None:
                            corpus.append(str(d["code"]))
                        if d.get("message"):
                            corpus.append(str(d["message"]))

    if result.stdout.lstrip().startswith("{"):
        try:
            doc = json.loads(result.stdout)
        except json.JSONDecodeError:
            doc = None
        if isinstance(doc, dict) and isinstance(doc.get("runs"), list):
            for run in doc["runs"]:
                if isinstance(run, dict):
                    for res in run.get("results", []):
                        if isinstance(res, dict):
                            if res.get("ruleId"):
                                corpus.append(str(res["ruleId"]))
                            msg = res.get("message")
                            if isinstance(msg, dict) and msg.get("text"):
                                corpus.append(str(msg["text"]))
    return corpus


def _check_sarif(sarif_cfg: dict[str, Any], result: ExecResult) -> list[str]:
    failures: list[str] = []
    if "file" in sarif_cfg:
        target, err = _read_ws_file_safely(result.workspace, str(sarif_cfg["file"]))
        if err or target is None:
            return [f"sarif_checks: {err}"]
        if not target.is_file():
            return [f"sarif_checks: missing file {sarif_cfg['file']!r}"]
        raw_text = target.read_text(encoding="utf-8", errors="replace")
    else:
        raw_text = result.stdout

    try:
        doc = json.loads(raw_text)
    except json.JSONDecodeError as exc:
        return [f"sarif_checks: output is not valid JSON: {exc}"]

    if not isinstance(doc, dict):
        return ["sarif_checks: top-level SARIF document must be a JSON object"]

    if doc.get("version") != "2.1.0":
        failures.append(
            f"sarif_checks: expected SARIF version '2.1.0', got {doc.get('version')!r}"
        )

    runs = doc.get("runs")
    if not isinstance(runs, list) or not runs:
        failures.append("sarif_checks: expected non-empty 'runs' array")
        return failures

    all_results: list[dict[str, Any]] = []
    for idx, run in enumerate(runs):
        if not isinstance(run, dict):
            failures.append(f"sarif_checks: runs[{idx}] must be an object")
            continue
        driver = (run.get("tool") or {}).get("driver") if isinstance(run.get("tool"), dict) else None
        if not isinstance(driver, dict) or not isinstance(driver.get("name"), str) or not driver.get("name"):
            failures.append(f"sarif_checks: runs[{idx}].tool.driver.name missing")
        res_list = run.get("results")
        if not isinstance(res_list, list):
            failures.append(f"sarif_checks: runs[{idx}].results must be a list")
        else:
            for r in res_list:
                if isinstance(r, dict):
                    all_results.append(r)

    if "min_results" in sarif_cfg and len(all_results) < sarif_cfg["min_results"]:
        failures.append(
            f"sarif_checks: expected >= {sarif_cfg['min_results']} results, got {len(all_results)}"
        )
    if "max_results" in sarif_cfg and len(all_results) > sarif_cfg["max_results"]:
        failures.append(
            f"sarif_checks: expected <= {sarif_cfg['max_results']} results, got {len(all_results)}"
        )

    observed_rules = {str(r.get("ruleId")) for r in all_results if r.get("ruleId")}
    for expected_rule in sarif_cfg.get("rule_ids", []):
        if expected_rule not in observed_rules:
            failures.append(
                f"sarif_checks: missing ruleId {expected_rule!r} (found {sorted(observed_rules)})"
            )

    flow_texts: list[str] = []
    has_flows = False
    for res in all_results:
        for cf in res.get("codeFlows", []) or []:
            if not isinstance(cf, dict):
                continue
            for tf in cf.get("threadFlows", []) or []:
                if not isinstance(tf, dict):
                    continue
                locs = tf.get("locations", []) or []
                if locs:
                    has_flows = True
                for tfl in locs:
                    if not isinstance(tfl, dict):
                        continue
                    loc = tfl.get("location") if isinstance(tfl.get("location"), dict) else tfl
                    if isinstance(loc, dict):
                        msg = loc.get("message")
                        if isinstance(msg, dict) and msg.get("text"):
                            flow_texts.append(str(msg["text"]))
                        phys = loc.get("physicalLocation")
                        if isinstance(phys, dict):
                            art = phys.get("artifactLocation")
                            if isinstance(art, dict) and art.get("uri"):
                                flow_texts.append(str(art["uri"]))
                            reg = phys.get("region")
                            if isinstance(reg, dict):
                                snip = reg.get("snippet")
                                if isinstance(snip, dict) and snip.get("text"):
                                    flow_texts.append(str(snip["text"]))

    if "has_code_flows" in sarif_cfg:
        want = bool(sarif_cfg["has_code_flows"])
        if want and not has_flows:
            failures.append("sarif_checks: expected non-empty codeFlows/threadFlows")
        if not want and has_flows:
            failures.append("sarif_checks: expected no codeFlows, but found some")

    joined_flows = "\n".join(flow_texts)
    for needle in sarif_cfg.get("code_flow_contains", []):
        if needle not in joined_flows:
            failures.append(
                f"sarif_checks: codeFlows missing expected substring {needle!r}"
            )

    for check in sarif_cfg.get("checks", []):
        failures.extend(evaluate_json_check(doc, check, "sarif_checks"))

    return failures


def _check_lsp(lsp_cfg: dict[str, Any], result: ExecResult) -> list[str]:
    if result.lsp_result is None:
        return ["lsp_checks: case did not execute an LSP session"]

    lsp_res = result.lsp_result
    failures: list[str] = []

    if lsp_cfg.get("no_errors", True):
        for resp in lsp_res.ordered_responses:
            if "error" in resp and resp["error"] is not None:
                failures.append(
                    f"lsp_checks: unexpected JSON-RPC error response: {resp!r}"
                )

    if "capabilities" in lsp_cfg:
        init_resp = lsp_res.initialize_response
        if init_resp is None:
            failures.append("lsp_checks.capabilities: no initialize response captured")
        else:
            caps = (
                init_resp.get("result", {}).get("capabilities", {})
                if isinstance(init_resp.get("result"), dict)
                else {}
            )
            for check in _normalize_json_checks(lsp_cfg["capabilities"]):
                p = check["path"]
                target_doc: Any = caps
                if p.startswith("$.result") or p.startswith("$.error") or p.startswith("$.id"):
                    target_doc = init_resp
                elif p.startswith("$.capabilities") and "capabilities" not in caps:
                    target_doc = init_resp.get("result", {})
                failures.extend(
                    evaluate_json_check(target_doc, check, "lsp_checks.capabilities")
                )

    for rcheck in lsp_cfg.get("responses", []):
        if not isinstance(rcheck, dict):
            failures.append("lsp_checks.responses: entry must be an object")
            continue
        target_resp: Optional[dict[str, Any]] = None
        if "step" in rcheck:
            step = rcheck["step"]
            for entry in lsp_res.request_results:
                if entry["step"] == step:
                    target_resp = entry["response"]
                    break
        elif "id" in rcheck:
            target_resp = lsp_res.responses.get(rcheck["id"])
        else:
            failures.append("lsp_checks.responses: entry must specify 'step' or 'id'")
            continue

        if target_resp is None:
            failures.append(
                f"lsp_checks.responses: no response found for {rcheck!r}"
            )
            continue
        if "path" in rcheck:
            failures.extend(
                evaluate_json_check(target_resp, rcheck, "lsp_checks.responses")
            )

    for dcheck in lsp_cfg.get("diagnostics", []):
        raw_uri = str(dcheck["uri"])
        if not raw_uri.startswith("file://") and not os.path.isabs(raw_uri):
            raw_uri = str(Path(result.workspace) / raw_uri)
        nuri = normalize_uri(raw_uri)
        diags = lsp_res.diagnostics_by_uri.get(nuri)
        if diags is None:
            failures.append(
                f"lsp_checks.diagnostics: no publishDiagnostics received for {dcheck['uri']!r} "
                f"(normalized {nuri!r}; received URIs: {sorted(lsp_res.diagnostics_by_uri.keys())})"
            )
            continue

        if "count" in dcheck and len(diags) != dcheck["count"]:
            failures.append(
                f"lsp_checks.diagnostics[{dcheck['uri']}]: expected count {dcheck['count']}, got {len(diags)}"
            )
        if "min_count" in dcheck and len(diags) < dcheck["min_count"]:
            failures.append(
                f"lsp_checks.diagnostics[{dcheck['uri']}]: expected min_count {dcheck['min_count']}, got {len(diags)}"
            )
        if "max_count" in dcheck and len(diags) > dcheck["max_count"]:
            failures.append(
                f"lsp_checks.diagnostics[{dcheck['uri']}]: expected max_count {dcheck['max_count']}, got {len(diags)}"
            )

        codes = [str(d.get("code")) for d in diags if d.get("code") is not None]
        msgs = [str(d.get("message", "")) for d in diags]
        joined_msgs = "\n".join(msgs)

        for code in dcheck.get("contains_code", []):
            if code not in codes and code not in joined_msgs:
                failures.append(
                    f"lsp_checks.diagnostics[{dcheck['uri']}]: missing code {code!r} (codes={codes})"
                )
        for needle in dcheck.get("contains_message", []):
            if needle not in joined_msgs:
                failures.append(
                    f"lsp_checks.diagnostics[{dcheck['uri']}]: missing message {needle!r} in {msgs!r}"
                )
        for needle in dcheck.get("not_contains_message", []):
            if needle in joined_msgs:
                failures.append(
                    f"lsp_checks.diagnostics[{dcheck['uri']}]: unexpected message {needle!r}"
                )
        if "has_related_info" in dcheck:
            has_rel = any(bool(d.get("relatedInformation")) for d in diags)
            if bool(dcheck["has_related_info"]) != has_rel:
                failures.append(
                    f"lsp_checks.diagnostics[{dcheck['uri']}]: expected has_related_info={dcheck['has_related_info']}, got {has_rel}"
                )

    return failures


def _check_files(file_checks: dict[str, Any], ws: str) -> list[str]:
    failures: list[str] = []
    for rel_path, spec in file_checks.items():
        target, err = _read_ws_file_safely(ws, rel_path)
        if err or target is None:
            failures.append(f"file_checks[{rel_path!r}]: {err}")
            continue
        exists = target.exists()
        if "exists" in spec:
            want_exists = bool(spec["exists"])
            if want_exists != exists:
                failures.append(
                    f"file_checks[{rel_path!r}]: expected exists={want_exists}, got {exists}"
                )
                continue
            if not want_exists:
                continue
        elif not exists:
            failures.append(f"file_checks[{rel_path!r}]: file does not exist")
            continue

        need_text = any(
            k in spec for k in ("contains", "not_contains", "regex", "json_checks")
        )
        if not need_text:
            continue
        if not target.is_file():
            failures.append(f"file_checks[{rel_path!r}]: path is not a regular file")
            continue
        text = target.read_text(encoding="utf-8", errors="replace")
        for needle in spec.get("contains", []):
            if needle not in text:
                failures.append(
                    f"file_checks[{rel_path!r}]: missing substring {needle!r}"
                )
        for needle in spec.get("not_contains", []):
            if needle in text:
                failures.append(
                    f"file_checks[{rel_path!r}]: unexpectedly contained {needle!r}"
                )
        for pat in spec.get("regex", []):
            if not re.search(pat, text, re.MULTILINE):
                failures.append(
                    f"file_checks[{rel_path!r}]: did not match regex {pat!r}"
                )
        if "json_checks" in spec:
            try:
                doc = json.loads(text)
            except json.JSONDecodeError as exc:
                failures.append(
                    f"file_checks[{rel_path!r}].json_checks: invalid JSON: {exc}"
                )
            else:
                for check in _normalize_json_checks(spec["json_checks"]):
                    failures.extend(
                        evaluate_json_check(
                            doc, check, f"file_checks[{rel_path!r}].json_checks"
                        )
                    )
    return failures


def evaluate_case(
    case: TestCase,
    result: ExecResult,
    *,
    cinch: str,
    base: str,
) -> list[str]:
    """Evaluate all expectations for a TestCase against ExecResult."""
    if result.timed_out:
        return [f"execution timed out after {result.duration_ms:.0f}ms"]

    expect = expand_placeholders(
        case.expect, ws=result.workspace, cinch=cinch, base=base
    )
    failures: list[str] = []

    if result.error:
        failures.append(result.error)

    failures.extend(_check_exit_code(case, result))
    failures.extend(_check_text_expectations(expect, result))

    if "diagnostic_codes" in expect:
        corpus = _collect_diagnostic_corpus(result)
        joined = "\n".join(corpus)
        for code in expect["diagnostic_codes"]:
            if code not in joined:
                failures.append(
                    f"diagnostic_codes: expected code {code!r} not found in stdio/LSP/SARIF"
                )

    if "json_checks" in expect:
        checks = _normalize_json_checks(expect["json_checks"])
        parsed_cache: dict[str, Any] = {}
        for check in checks:
            file_key = check.get("file", "<stdout>")
            if file_key not in parsed_cache:
                if file_key == "<stdout>":
                    raw = result.stdout
                else:
                    target, err = _read_ws_file_safely(result.workspace, str(file_key))
                    if err or target is None or not target.is_file():
                        failures.append(
                            f"json_checks: unable to read {file_key!r}: {err or 'missing'}"
                        )
                        parsed_cache[file_key] = None
                        continue
                    raw = target.read_text(encoding="utf-8", errors="replace")
                try:
                    parsed_cache[file_key] = json.loads(raw)
                except json.JSONDecodeError as exc:
                    failures.append(
                        f"json_checks ({file_key}): invalid JSON: {exc}"
                    )
                    parsed_cache[file_key] = None
                    continue
            doc = parsed_cache[file_key]
            if doc is not None:
                failures.extend(evaluate_json_check(doc, check, f"json_checks({file_key})"))

    if "sarif_checks" in expect:
        failures.extend(_check_sarif(expect["sarif_checks"], result))

    if "lsp_checks" in expect:
        failures.extend(_check_lsp(expect["lsp_checks"], result))

    if "file_checks" in expect:
        failures.extend(_check_files(expect["file_checks"], result.workspace))

    return failures

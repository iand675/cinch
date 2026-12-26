"""Deterministic scheduler and heap journal checks, independent of host timing."""

import json
import tempfile
import unittest
from pathlib import Path

from cinch_flight import decode, intervals
from cinch_profile import analyze
from cinch_samply import TaskIndex


def lane(tid, *events, overwritten=0):
    return {"tid": tid, "events": events, "overwritten": overwritten}


def replay(*lanes, heap=None):
    raw = {
        "version": 1,
        "service": "test",
        "traceId": "a" * 32,
        "pid": 3,
        "reason": "exit",
        "start": 0,
        "lost": 0,
        "lanes": lanes,
    }
    if heap:
        raw["heap"] = heap
    with tempfile.TemporaryDirectory() as root:
        path = Path(root) / "trace.flight.json"
        path.write_text(json.dumps(raw))
        profile, trace = decode(path)
    spans = trace["resourceSpans"][0]["scopeSpans"][0]["spans"]
    return analyze(profile, spans), profile, spans


class FlightTest(unittest.TestCase):
    def test_timer_service_is_distinct_from_ready_queue_and_dispatch(self):
        view, _, spans = replay(
            lane(
                11,
                [0, 0, "main", 0],
                [1, 1, "cinch.task", 0],
                [2, 1, "enqueue", 0],
                [3, 0, "join", 0],
                [4, 1, "dispatch", 1],
                [5, 1, "start", 0],
                [6, 1, "sleep", 0],
                [7, 1, "deadline", 66],
                [265, 1, "timer", 66],
                [277, 1, "dispatch", 1],
                [278, 1, "resume", 0],
                [280, 1, "finish", 0],
                [281, 0, "wake", 1],
                [284, 0, "resume", 0],
                [285, 0, "exit", 0],
            )
        )
        states = list(intervals(spans[1]))
        self.assertIn((6, 66, "sleep", None), states)
        self.assertIn((66, 265, "timer late", None), states)
        self.assertIn((265, 277, "queued", None), states)
        self.assertIn((277, 278, "dispatch", "11"), states)
        self.assertEqual(view["schedule"]["wakes"], [[281, 1, 0]])
        self.assertEqual(view["schedule"]["queue"]["p99"], 12)
        self.assertEqual(sum(b - a for a, b, _, _ in states), 279)

    def test_early_wake_never_invents_timer_lateness(self):
        view, _, spans = replay(
            lane(
                11,
                [0, 0, "main", 0],
                [1, 0, "wake", 0],
                [3, 0, "sleep", 0],
                [4, 0, "deadline", 50],
                [5, 0, "wake", 0],
                [90, 0, "resume", 0],
                [100, 0, "exit", 0],
            )
        )
        self.assertEqual(
            list(intervals(spans[0])),
            [
                (0, 3, "running", "11"),
                (3, 5, "sleep", None),
                (5, 90, "queued", None),
                (90, 100, "running", "11"),
            ],
        )
        self.assertFalse(
            any(d["kind"] == "timer late" for d in view["schedule"]["delays"])
        )

    def test_unknown_task_never_aliases_main_or_hides_worker_activity(self):
        unknown = (1 << 64) - 1
        view, _, spans = replay(
            lane(11, [0, 0, "main", 0], [1, 0, "join", 0], [10, 0, "exit", 0]),
            lane(
                12,
                [2, unknown, "idle", 1],
                [4, unknown, "active", 1],
                [5, unknown, "resume", 0],
                [6, 0, "wake", unknown],
            ),
        )
        self.assertEqual(len(spans), 1)
        self.assertEqual(view["schedule"]["wakes"], [])
        self.assertEqual(view["schedule"]["workers"]["12"], [[2, 4, -1]])

    def test_worker_migration_after_yield_and_steal(self):
        view, profile, spans = replay(
            lane(
                11,
                [0, 0, "main", 0],
                [1, 1, "cinch.task", 0],
                [2, 0, "join", 0],
                [3, 1, "start", 0],
                [1000000, 1, "yield_ready", 0],
                [8000000, 0, "exit", 0],
            ),
            lane(
                12,
                [2000000, 1, "steal", 1],
                [3000000, 1, "yield_dispatch", 2],
                [7000000, 1, "finish", 0],
            ),
        )
        index = TaskIndex(spans, profile["dictionary"]["linkTable"])
        self.assertEqual(index.lookup(12, 4000000, 5000000), 2)
        self.assertEqual(index.lookup(11, 4000000, 5000000), 0)
        self.assertEqual(view["schedule"]["steals"], 1)

    def test_wrap_trims_every_lane_and_marks_partial_lifetimes(self):
        view, _, _ = replay(
            lane(11, [0, 0, "main", 0], [1, 1, "cinch.task", 0], [20, 0, "exit", 0]),
            lane(
                12,
                [10, 1, "steal", 1],
                [12, 1, "dispatch", 2],
                [13, 1, "resume", 0],
                overwritten=5,
            ),
        )
        self.assertEqual(view["duration"], 10)
        self.assertTrue(all(t["partial"] for t in view["tasks"]))
        self.assertEqual(view["tasks"][1]["states"][0], [0, 2, "unknown", None])
        self.assertIsNone(view["tasks"][1]["parent"])

    def test_live_blocks_before_window_keep_unknown_links(self):
        view, _, _ = replay(
            lane(11, [10, 0, "main", 0], [30, 0, "exit", 0]),
            heap={
                "period": 16,
                "pruned": 0,
                "lost": 0,
                "symbols": {"12": "caller"},
                "blocks": [[8, 1, 0, 48, [12]], [0, 15, 20, 16, [12]]],
            },
        )
        self.assertEqual(view["signals"]["live"]["rows"][0][1:4], [48, 1, -1])
        self.assertEqual(view["lifetimes"], [[5, 10, 16, 0, 1]])

    def test_a_busy_peer_is_not_evidence_about_the_timer_worker(self):
        view, _, _ = replay(
            lane(
                11,
                [0, 0, "main", 0],
                [1, 1, "cinch.task", 0],
                [2, 0, "sleep", 0],
                [3, 0, "deadline", 20],
                [40, 0, "timer", 20],
                [41, 0, "resume", 0],
                [100, 0, "exit", 0],
            ),
            lane(12, [4, 1, "start", 0], [90, 1, "finish", 0]),
        )
        delay = next(d for d in view["schedule"]["delays"] if d["kind"] == "timer late")
        self.assertIsNone(delay["owner"])
        self.assertEqual(delay["thread"], "11")

    def test_lost_worker_events_disable_cpu_links(self):
        _, profile, spans = replay(
            lane(11, [0, 0, "main", 0], [10000000, 0, "exit", 0])
        )
        spans[0]["attributes"].append(
            {"key": "cinch.runtime.dropped_worker_events", "value": {"intValue": "1"}}
        )
        index = TaskIndex(spans, profile["dictionary"]["linkTable"])
        self.assertEqual(index.lookup(11, 1000000, 2000000), 0)

    def test_block_weights_and_escaped_tags(self):
        view, _, _ = replay(
            lane(11, [10, 0, "main", 0], [30, 0, "exit", 0]),
            heap={
                "period": 16,
                "pruned": 0,
                "lost": 0,
                "symbols": {},
                "blocks": [[0, 12, 14, 16, [], "ctor", 32, 300]],
            },
        )
        row = view["signals"]["allocated_objects"]["rows"][0]
        self.assertEqual(row[1], 0.5)
        self.assertEqual(view["stacks"][row[2]][0], "ctor #300 · 32 B")
        self.assertEqual(view["signals"]["churn"]["rows"][0][1], 16)

    def test_lost_blocks_suppress_heap_snapshot(self):
        view, _, _ = replay(
            lane(11, [10, 0, "main", 0], [30, 0, "exit", 0]),
            heap={
                "period": 16,
                "pruned": 0,
                "lost": 1,
                "symbols": {},
                "blocks": [[0, 12, 0, 16, [], "ctor", 32, 0]],
            },
        )
        self.assertNotIn("live", view["signals"])
        self.assertNotIn("churn", view["signals"])
        self.assertEqual(view["lifetimes"], [])
        self.assertTrue(any("incomplete" in note for note in view["notes"]))


if __name__ == "__main__":
    unittest.main()

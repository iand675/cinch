//! Exercise the selected compiler's linked runtime, including one-worker
//! helping (parent and child execute on the same thread).
mod common;

use common::{cinch_corpus::source, source_frontend::run_project_build};
use serde_json::Value;
use std::path::Path;
use std::process::Command;

fn ns(field: &Value) -> u64 {
    field.as_str().unwrap().parse().unwrap()
}

fn read(dir: &Path, suffix: &str) -> Value {
    let files: Vec<_> = std::fs::read_dir(dir)
        .unwrap()
        .map(|f| f.unwrap().path())
        .filter(|p| p.to_string_lossy().ends_with(suffix))
        .collect();
    assert_eq!(files.len(), 1);
    serde_json::from_slice(&std::fs::read(&files[0]).unwrap()).unwrap()
}

fn check_capture(dir: &Path, service: &str) {
    let traces = read(dir, ".traces.json");
    let profiles = read(dir, ".profiles.json");
    let resource = &traces["resourceSpans"][0];
    let peer = &profiles["resourceProfiles"][0];
    assert_eq!(resource["resource"], peer["resource"]);
    assert_eq!(
        resource["resource"]["attributes"][0]["value"]["stringValue"],
        service
    );
    let spans = resource["scopeSpans"][0]["spans"].as_array().unwrap();
    assert_eq!(spans.len(), 4);
    let root = &spans[0];
    assert_eq!(root["name"], "cinch.main");
    assert!(root.get("parentSpanId").is_none());
    let trace = root["traceId"].as_str().unwrap();
    assert_eq!(trace.len(), 32);
    assert_ne!(u128::from_str_radix(trace, 16).unwrap(), 0);
    let mut ids = std::collections::HashSet::new();
    let mut nested = false;
    for span in spans {
        assert_eq!(span["traceId"], trace);
        let id = span["spanId"].as_str().unwrap();
        assert_eq!(id.len(), 16);
        assert_ne!(u64::from_str_radix(id, 16).unwrap(), 0);
        assert!(ids.insert(id));
        if let Some(parent) = span["parentSpanId"].as_str() {
            let outer = spans.iter().find(|s| s["spanId"] == parent).unwrap();
            assert_ne!(id, parent);
            assert!(ns(&outer["startTimeUnixNano"]) <= ns(&span["startTimeUnixNano"]));
            assert!(ns(&outer["endTimeUnixNano"]) >= ns(&span["endTimeUnixNano"]));
            assert_eq!(span["events"][0]["name"], "cinch.task.start");
            if outer["name"] != "cinch.main" {
                nested = true;
                assert_eq!(span["events"][1]["name"], "cinch.task.yield");
                assert!(span["events"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .skip(2)
                    .any(|e| e["name"] == "cinch.task.resume"));
            }
        }
        let mut last = ns(&span["startTimeUnixNano"]);
        for event in span["events"].as_array().unwrap() {
            let t = ns(&event["timeUnixNano"]);
            assert!(t >= last);
            last = t;
        }
        assert!(ns(&span["endTimeUnixNano"]) >= last);
        if cfg!(all(
            target_pointer_width = "64",
            any(target_os = "linux", target_os = "macos")
        )) {
            assert_eq!(span["attributes"][0]["key"], "cinch.task.cpu_time_ns");
            ns(&span["attributes"][0]["value"]["intValue"]);
        }
    }
    assert!(nested);
    let mut slept = false;
    for span in spans {
        for event in span["events"].as_array().unwrap() {
            if event["name"] == "cinch.task.park_timeout"
                && event["attributes"][0]["value"]["stringValue"] == "sleep"
            {
                slept = true;
            }
            if cfg!(target_os = "macos") && event["name"] == "cinch.task.start" {
                assert_eq!(event["attributes"][0]["key"], "thread.id");
                assert!(ns(&event["attributes"][0]["value"]["intValue"]) > 0);
            }
        }
    }
    assert!(slept);
    let d = &profiles["dictionary"];
    let signals = peer["scopeProfiles"][0]["profiles"].as_array().unwrap();
    let attribute = |value: &Value| {
        let i = value["attributeIndices"][0].as_u64().unwrap() as usize;
        d["attributeTable"][i]["value"]["stringValue"]
            .as_str()
            .unwrap()
    };
    let total = |value: &Value| {
        value["samples"]
            .as_array()
            .unwrap()
            .iter()
            .flat_map(|sample| sample["values"].as_array().unwrap())
            .map(ns)
            .sum::<u64>()
    };
    assert_eq!(signals.len(), 4);
    let profile = &signals[0];
    assert_eq!(attribute(&signals[1]), "peak");
    assert_eq!(attribute(&signals[2]), "return");
    assert!(total(&signals[1]) > 0);
    assert!(total(profile) >= total(&signals[1]));
    assert!(total(&signals[1]) >= total(&signals[2]));
    assert!(signals[3]["samples"]
        .as_array()
        .unwrap()
        .iter()
        .any(|sample| {
            attribute(sample) == "sleep"
                && sample["linkIndex"].as_u64().unwrap() > 1
                && ns(&sample["values"][0]) >= 10_000
        }));
    let start = ns(&profile["timeUnixNano"]);
    let end = start + ns(&profile["durationNano"]);
    assert_eq!(d["stringTable"][0], "");
    assert_eq!(d["stringTable"][1], "allocated_space");
    assert_eq!(d["stringTable"][2], "bytes");
    let mut linked_child = false;
    let mut has_frames = false;
    for sample in profile["samples"].as_array().unwrap() {
        let idx = |key: &str| sample[key].as_u64().unwrap() as usize;
        let link = &d["linkTable"][idx("linkIndex")];
        assert_eq!(link["traceId"], trace);
        let span = spans
            .iter()
            .find(|s| s["spanId"] == link["spanId"])
            .unwrap();
        linked_child |= span["name"] == "cinch.task";
        let times = sample["timestampsUnixNano"].as_array().unwrap();
        let values = sample["values"].as_array().unwrap();
        let fields: std::collections::HashMap<_, _> = sample["attributeIndices"]
            .as_array()
            .unwrap()
            .iter()
            .map(|index| {
                let item = &d["attributeTable"][index.as_u64().unwrap() as usize];
                let key = d["stringTable"][item["keyStrindex"].as_u64().unwrap() as usize]
                    .as_str()
                    .unwrap();
                (key, &item["value"])
            })
            .collect();
        let kind = fields["cinch.heap.kind"]["stringValue"].as_str().unwrap();
        assert!(!kind.is_empty());
        assert_eq!(
            fields.contains_key("cinch.heap.constructor_tag"),
            kind == "ctor"
        );
        let size = ns(&fields["cinch.heap.block_bytes"]["intValue"]);
        assert!(values.iter().all(|v| ns(v) == size));
        if let Some(freed) = fields.get("cinch.heap.free_unix_ns") {
            assert!(times.iter().all(|t| ns(t) <= ns(&freed["intValue"])));
        }
        assert_eq!(times.len(), values.len());
        for (timestamp, value) in times.iter().zip(values) {
            let time = ns(timestamp);
            assert!((start..end).contains(&time));
            assert!(
                (ns(&span["startTimeUnixNano"])..=ns(&span["endTimeUnixNano"])).contains(&time)
            );
            assert!(ns(value) > 0);
        }
        if idx("stackIndex") != 0 {
            for id in d["stackTable"][idx("stackIndex")]["locationIndices"]
                .as_array()
                .unwrap()
            {
                let frame = &d["locationTable"][id.as_u64().unwrap() as usize];
                assert_ne!(ns(&frame["address"]), 0);
                has_frames = true;
            }
        }
    }
    assert!(linked_child);
    if cfg!(any(
        target_os = "macos",
        all(target_os = "linux", target_env = "gnu")
    )) {
        assert!(has_frames);
    }
}

#[test]
fn nested_tasks_and_allocations_share_context() {
    let tmp = tempfile::tempdir().unwrap();
    let service = "test \"service\"\nλ";
    let out = tmp.path().join("one");
    let (exit, stdout, ()) = run_project_build(
        &[("Main.cinch", source("runtime_otel", "tasks"))],
        b"",
        &[
            ("CINCH_THREADS", "1"),
            ("CINCH_OTEL_HEAP", "exact"),
            ("CINCH_OTEL_FLIGHT", "0"),
            ("CINCH_OTEL_DIR", out.to_str().unwrap()),
            ("OTEL_SERVICE_NAME", service),
        ],
        false,
        |exe| {
            let run = |dir: &Path, mode: &str| {
                Command::new(exe)
                    .env("CINCH_OTEL_DIR", dir)
                    .env("CINCH_OTEL_HEAP", mode)
                    .env("CINCH_OTEL_FLIGHT", "0")
                    .env("OTEL_SERVICE_NAME", service)
                    .env("CINCH_THREADS", "2")
                    .output()
                    .unwrap()
            };
            let disabled = run(Path::new(""), "exact");
            assert!(disabled.status.success());
            assert!(!String::from_utf8_lossy(&disabled.stderr).contains("runtime telemetry"));
            let multi = tmp.path().join("two");
            let enabled = run(&multi, "exact");
            assert!(enabled.status.success(), "{enabled:?}");
            assert_eq!(disabled.stdout, enabled.stdout);
            check_capture(&multi, service);
            for mode in ["off", "8"] {
                let dir = tmp.path().join(mode);
                let result = run(&dir, mode);
                assert!(result.status.success());
                let doc = read(&dir, ".profiles.json");
                let profiles = doc["resourceProfiles"][0]["scopeProfiles"][0]["profiles"]
                    .as_array()
                    .unwrap();
                assert_eq!(profiles.len(), if mode == "off" { 1 } else { 2 });
                if mode == "8" {
                    assert_eq!(profiles[0]["period"], "8");
                    assert!(!profiles[0]["samples"].as_array().unwrap().is_empty());
                }
            }
            let flight = tmp.path().join("flight");
            let status = Command::new(exe)
                .env("CINCH_OTEL_DIR", &flight)
                .env("CINCH_OTEL_FLIGHT", "1")
                .env("CINCH_FLIGHT_TRIGGER_BYTES", "1")
                .env("CINCH_FLIGHT_TRIGGER_MS", "0")
                .env("CINCH_FLIGHT_EVENTS", "256")
                .env("CINCH_OTEL_HEAP", "8")
                .env("CINCH_THREADS", "1")
                .output()
                .unwrap();
            assert!(status.status.success(), "{status:?}");
            assert_eq!(status.stdout, disabled.stdout);
            let final_doc = read(&flight, ".exit.flight.json");
            let incident = read(&flight, ".memory.flight.json");
            assert_eq!(incident["traceId"], final_doc["traceId"]);
            assert_eq!(final_doc["lost"], 0);
            let blocks = final_doc["heap"]["blocks"].as_array().unwrap();
            assert!(!blocks.is_empty());
            for block in blocks {
                assert_eq!(block.as_array().unwrap().len(), 8);
                assert!(block[6].as_u64().unwrap() > 0);
                assert_eq!(block[5] == "ctor", block[7].is_u64());
            }
            let entries: Vec<_> = final_doc["lanes"]
                .as_array()
                .unwrap()
                .iter()
                .flat_map(|lane| lane["events"].as_array().unwrap())
                .collect();
            assert!(entries.iter().any(|e| e[2] == "sleep"));
            assert!(entries.iter().any(|e| e[2] == "finish"));
            if entries.iter().any(|e| e[2] == "dispatch") {
                assert!(entries.iter().any(|e| e[2] == "deadline"));
                assert!(entries.iter().any(|e| e[2] == "wake"));
            }
            let failure = run(exe, "exact");
            assert!(failure.status.success());
            assert!(String::from_utf8_lossy(&failure.stderr)
                .contains("could not write runtime telemetry"));
            Ok(())
        },
    )
    .unwrap();
    assert_eq!((exit, stdout.as_str()), (0, ""));
    check_capture(&out, service);
}

#[test]
fn three_same_shape_constructors_have_distinct_allocation_results() {
    let (exit, _, ir) =
        common::source_frontend::run_project_with_ir(source("runtime_otel", "constructors"))
            .unwrap();
    assert_eq!(exit, 0);
    if common::external_frontend::configured().unwrap().is_none() {
        return;
    }
    let mut results = std::collections::HashSet::new();
    for name in ["m.Main.Ticket", "m.Main.Seat", "m.Main.Booking"] {
        let value = ir
            .lines()
            .filter_map(|line| line.trim().strip_prefix("; cinch.ctor "))
            .find_map(|marker| {
                let (value, ctor) = marker.split_once(' ')?;
                (ctor == name).then_some(value)
            })
            .unwrap_or_else(|| panic!("missing allocation identity for {name}"));
        assert!(results.insert(value));
        assert!(ir.contains(&format!("  {value} = ptrtoint ptr ")));
    }
}

#[test]
fn packed_colour_only_allocates_its_enclosing_packet() {
    let (exit, _, ir) =
        common::source_frontend::run_project_with_ir(source("runtime_otel", "packed")).unwrap();
    assert_eq!(exit, 0);
    if common::external_frontend::configured().unwrap().is_some() {
        let names: Vec<_> = ir
            .lines()
            .filter_map(|s| s.trim().strip_prefix("; cinch.ctor "))
            .filter_map(|s| s.split_once(' ').map(|(_, name)| name))
            .collect();
        assert_eq!(names, ["m.Main.Packet"]);
    }
}

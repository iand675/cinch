//! Local JSON sink. One resource and instrumentation scope per program.
//! Keep the experimental Profiles dictionary separate from stable spans.
use super::{Capture, Sample};
use std::collections::{BTreeMap, HashMap};
use std::io::{self, Write};
use std::path::Path;

fn quote(value: &str) -> String {
    let mut out = String::from("\"");
    crate::watch_core::json_escape_into(value, &mut out);
    out.push('"');
    out
}

fn array(entries: impl Iterator<Item = String>) -> String {
    format!("[{}]", entries.collect::<Vec<_>>().join(","))
}

fn resource(s: &Capture) -> String {
    let service = quote(&s.service);
    let pid = std::process::id();
    format!(
        r#"{{"attributes":[{{"key":"service.name","value":{{"stringValue":{service}}}}},{{"key":"process.pid","value":{{"intValue":"{pid}"}}}}]}}"#
    )
}

fn ids(s: &Capture, index: usize) -> String {
    format!(
        r#""traceId":"{:032x}","spanId":"{:016x}""#,
        s.trace_id,
        s.span_seed + index as u64
    )
}

fn integer(key: &str, value: u64) -> String {
    format!(r#"{{"key":"{key}","value":{{"intValue":"{value}"}}}}"#)
}

fn traces(s: &Capture, end: u64) -> String {
    let resource = resource(s);
    let spans = array(s.spans.iter().enumerate().map(|(i, span)| {
        let mut fields = vec![
            ids(s, i),
            format!(r#""name":"{}","kind":1,"flags":1"#, span.name),
            format!(r#""startTimeUnixNano":"{}""#, span.start),
            format!(r#""endTimeUnixNano":"{}""#, span.end.unwrap_or(end)),
            format!(r#""droppedEventsCount":{}"#, span.dropped),
        ];
        let mut attrs = Vec::new();
        if let Some(cpu_ns) = span.cpu_ns {
            attrs.push(integer("cinch.task.cpu_time_ns", cpu_ns));
        }
        if let Some(tid) = span.tid {
            attrs.push(integer("thread.id", tid));
        }
        if let Some(parent) = span.parent {
            fields.push(format!(
                r#""parentSpanId":"{:016x}""#,
                s.span_seed + parent as u64
            ));
        } else {
            attrs.push(integer("cinch.runtime.dropped_spans", s.dropped_spans));
            attrs.push(integer(
                "cinch.runtime.merged_allocation_samples",
                s.heap.merged,
            ));
            attrs.push(integer("cinch.runtime.dropped_park_ns", s.dropped_wait_ns));
            attrs.push(integer(
                "cinch.runtime.heap_period_bytes",
                s.heap.period as u64,
            ));
            attrs.push(integer(
                "cinch.runtime.dropped_allocation_samples",
                s.heap.dropped,
            ));
        }
        fields.push(format!(r#""attributes":[{}]"#, attrs.join(",")));
        if span.failed {
            fields.push(r#""status":{"code":2}"#.into());
        }
        let events = array(span.events.iter().map(|event| {
            let mut attrs = Vec::new();
            if let Some(tid) = event.tid {
                attrs.push(integer("thread.id", tid));
            }
            if let Some((key, value)) = event.detail {
                if key == "cinch.waker" {
                    attrs.push(format!(
                        r#"{{"key":"cinch.waker.span_id","value":{{"stringValue":"{:016x}"}}}}"#,
                        s.span_seed + value
                    ));
                } else {
                    attrs.push(integer(key, value));
                }
            }
            if let Some(reason) = event.reason {
                attrs.push(format!(
                    r#"{{"key":"cinch.wait.reason","value":{{"stringValue":{}}}}}"#,
                    quote(reason)
                ));
            }
            format!(
                r#"{{"timeUnixNano":"{}","name":"{}","attributes":[{}]}}"#,
                event.time,
                event.name,
                attrs.join(",")
            )
        }));
        fields.push(format!(r#""events":{events}"#));
        format!("{{{}}}", fields.join(","))
    }));
    format!(
        r#"{{"resourceSpans":[{{"resource":{resource},"scopeSpans":[{{"scope":{{"name":"cinch.runtime"}},"spans":{spans}}}]}}]}}"#
    )
}

// Every dictionary reserves its zero entry for the unknown value.
// Intern at export so native symbol lookup stays out of the allocator.
struct Dictionary {
    strings: Vec<String>,
    functions: Vec<String>,
    attributes: Vec<String>,
    locations: Vec<String>,
    stacks: Vec<String>,
    numbers: HashMap<(&'static str, u64), usize>,
    location_ids: HashMap<usize, usize>,
    stack_ids: HashMap<Vec<usize>, usize>,
}

impl Dictionary {
    fn new() -> Self {
        Self {
            strings: vec![quote(""), quote("allocated_space"), quote("bytes")],
            attributes: vec!["{}".into()],
            functions: vec!["{}".into()],
            locations: vec!["{}".into()],
            stacks: vec!["{}".into()],
            numbers: HashMap::new(),
            location_ids: HashMap::new(),
            stack_ids: HashMap::new(),
        }
    }

    fn location(&mut self, pc: usize) -> usize {
        if let Some(id) = self.location_ids.get(&pc) {
            return *id;
        }
        let id = self.locations.len();
        let mut location = format!(r#"{{"address":"{pc}""#);
        if let Some(name) = crate::sys::profile::symbol(pc) {
            let string = self.strings.len();
            self.strings.push(quote(&name));
            let function = self.functions.len();
            self.functions
                .push(format!(r#"{{"nameStrindex":{string}}}"#));
            location.push_str(&format!(r#","lines":[{{"functionIndex":{function}}}]"#));
        }
        location.push('}');
        self.locations.push(location);
        self.location_ids.insert(pc, id);
        id
    }

    fn stack(&mut self, frames: &[usize]) -> usize {
        if frames.is_empty() {
            return 0;
        }
        if let Some(id) = self.stack_ids.get(frames) {
            return *id;
        }
        let id = self.stacks.len();
        let locations = array(frames.iter().map(|pc| self.location(*pc).to_string()));
        self.stacks
            .push(format!(r#"{{"locationIndices":{locations}}}"#));
        self.stack_ids.insert(frames.to_vec(), id);
        id
    }

    fn string(&mut self, value: &str) -> usize {
        let quoted = quote(value);
        if let Some(i) = self.strings.iter().position(|v| *v == quoted) {
            return i;
        }
        self.strings.push(quoted);
        self.strings.len() - 1
    }

    fn number(&mut self, key: &'static str, number: u64) -> usize {
        if let Some(id) = self.numbers.get(&(key, number)) {
            return *id;
        }
        let name = self.string(key);
        let id = self.attributes.len();
        self.attributes.push(format!(
            r#"{{"keyStrindex":{name},"value":{{"intValue":"{number}"}}}}"#
        ));
        self.numbers.insert((key, number), id);
        id
    }

    fn attribute(&mut self, key: &str, value: &str) -> usize {
        let key = self.string(key);
        let entry = format!(
            r#"{{"keyStrindex":{key},"value":{{"stringValue":{}}}}}"#,
            quote(value)
        );
        if let Some(i) = self.attributes.iter().position(|v| *v == entry) {
            return i;
        }
        self.attributes.push(entry);
        self.attributes.len() - 1
    }
}

#[derive(Default)]
struct Series(BTreeMap<(usize, usize, Vec<usize>), Vec<(u64, u64)>>);

impl Series {
    fn push(&mut self, dict: &mut Dictionary, sample: &Sample, time: u64, attr: Option<usize>) {
        let link = sample.span.checked_add(1).unwrap_or(0);
        let stack = dict.stack(&sample.frames);
        let mut attributes: Vec<_> = attr.into_iter().collect();
        if let Some(block) = sample.block {
            attributes.push(dict.attribute("cinch.heap.kind", block.name()));
            attributes.push(dict.number("cinch.heap.block_bytes", block.size as u64));
            if let Some(tag) = block.tag {
                attributes.push(dict.number("cinch.heap.constructor_tag", tag));
            }
        }
        self.0
            .entry((stack, link, attributes))
            .or_default()
            .push((time, sample.value));
    }

    fn encode(
        self,
        dict: &mut Dictionary,
        kind: &str,
        unit: &str,
        start: u64,
        end: u64,
        extra: &str,
    ) -> String {
        let samples = array(self.0.into_iter().map(|((stack, link, attr), mut points)| {
            points.sort_unstable();
            let times = array(points.iter().map(|(t, _)| format!(r#""{t}""#)));
            let values = array(points.iter().map(|(_, v)| format!(r#""{v}""#)));
            let attrs = array(attr.into_iter().map(|i| i.to_string()));
            format!(r#"{{"stackIndex":{stack},"linkIndex":{link},"attributeIndices":{attrs},"values":{values},"timestampsUnixNano":{times}}}"#)
        }));
        let ty = dict.string(kind);
        let unit = dict.string(unit);
        let duration = (end - start).saturating_add(1);
        format!(
            r#"{{"sampleType":{{"typeStrindex":{ty},"unitStrindex":{unit}}},"timeUnixNano":"{start}","durationNano":"{duration}","samples":{samples}{extra}}}"#
        )
    }
}

fn profiles(s: &Capture, end: u64) -> String {
    let resource = resource(s);
    let mut dict = Dictionary::new();
    let mut profiles = Vec::new();
    if s.heap.period != 0 {
        let mut alloc = Series::default();
        for sample in &s.heap.samples {
            let released = sample
                .freed_at
                .map(|t| dict.number("cinch.heap.free_unix_ns", t));
            alloc.push(&mut dict, sample, sample.time, released);
        }
        let period = dict.string("allocated_bytes");
        let extra = format!(
            r#","periodType":{{"typeStrindex":{period},"unitStrindex":2}},"period":"{}""#,
            s.heap.period
        );
        profiles.push(alloc.encode(&mut dict, "allocated_space", "bytes", s.start, end, &extra));
    }
    // Never pass off a truncated allocation cohort as a live heap.
    if s.heap.period == 1 && s.heap.dropped == 0 {
        for (label, time) in [("peak", s.heap.peak_time.max(s.start)), ("return", end)] {
            let mut live = Series::default();
            for (i, sample) in s.heap.samples.iter().enumerate() {
                let present = if label == "peak" {
                    i < s.heap.peak && sample.freed_after.is_none_or(|n| n >= s.heap.peak)
                } else {
                    sample.freed_after.is_none()
                };
                if present {
                    live.push(&mut dict, sample, time, None);
                }
            }
            let attr = dict.attribute("cinch.heap.snapshot", label);
            profiles.push(live.encode(
                &mut dict,
                "inuse_space",
                "bytes",
                time,
                time,
                &format!(r#","attributeIndices":[{attr}]"#),
            ));
        }
    }
    let mut waits = Series::default();
    for (sample, reason) in &s.waits {
        let attr = dict.attribute("cinch.wait.reason", reason);
        waits.push(&mut dict, sample, sample.time, Some(attr));
    }
    profiles.push(waits.encode(&mut dict, "cinch.park", "nanoseconds", s.start, end, ""));
    let profile = profiles.join(",");
    let attributes = array(dict.attributes.into_iter());
    let links = array(
        std::iter::once(
            r#"{"traceId":"00000000000000000000000000000000","spanId":"0000000000000000"}"#.into(),
        )
        .chain((0..s.spans.len()).map(|i| format!("{{{}}}", ids(s, i)))),
    );
    let strings = array(dict.strings.into_iter());
    let functions = array(dict.functions.into_iter());
    let locations = array(dict.locations.into_iter());
    let stacks = array(dict.stacks.into_iter());
    let dictionary = format!(
        r#"{{"mappingTable":[{{}}],"locationTable":{locations},"functionTable":{functions},"linkTable":{links},"stringTable":{strings},"attributeTable":{attributes},"stackTable":{stacks}}}"#
    );
    format!(
        r#"{{"resourceProfiles":[{{"resource":{resource},"scopeProfiles":[{{"scope":{{"name":"cinch.runtime"}},"profiles":[{profile}]}}]}}],"dictionary":{dictionary}}}"#
    )
}

pub(super) fn write(s: &Capture, end: u64, dir: &Path) -> io::Result<()> {
    std::fs::create_dir_all(dir)?;
    for (signal, encode) in [
        ("traces", traces as fn(&Capture, u64) -> String),
        ("profiles", profiles),
    ] {
        let path = dir.join(format!("{:032x}.{signal}.json", s.trace_id));
        let mut options = std::fs::OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
        let mut file = options.open(path)?;
        writeln!(file, "{}", encode(s, end))?;
    }
    Ok(())
}

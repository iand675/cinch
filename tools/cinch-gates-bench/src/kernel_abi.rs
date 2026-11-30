//! Verify `.cinchif` `abi.layouts` for `#[repr(C)]` kernel structs against `clang`.

use crate::json::{self, JsonValue};
use crate::util::{host_machine_name, host_system_name, run_cmd, TempDir};
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

#[derive(Debug, Clone)]
pub struct KernelStructSpec {
    pub headers: Vec<String>,
    pub preamble: Option<String>,
    pub c_type: String,
    pub fields: Option<BTreeMap<String, String>>,
    pub allow_overalign: bool,
}

#[derive(Debug, Clone)]
pub struct ProbedField {
    pub offset: u64,
    pub size: u64,
}

#[derive(Debug, Clone)]
pub struct ProbedLayout {
    pub c_type: String,
    pub size: u64,
    pub align: u64,
    pub fields: Vec<(String, ProbedField)>,
}

pub fn builtin_kernel_structs() -> BTreeMap<String, KernelStructSpec> {
    let mut m = BTreeMap::new();
    let mut add = |key: &str, headers: &[&str], c_type: &str, fields: &[(&str, &str)]| {
        let mut fmap = BTreeMap::new();
        for &(k, v) in fields {
            fmap.insert(k.to_string(), v.to_string());
        }
        m.insert(
            key.to_string(),
            KernelStructSpec {
                headers: headers.iter().map(|s| s.to_string()).collect(),
                preamble: None,
                c_type: c_type.to_string(),
                fields: Some(fmap),
                allow_overalign: false,
            },
        );
    };

    add(
        "timespec",
        &["<time.h>"],
        "struct timespec",
        &[("tv_sec", "tv_sec"), ("tv_nsec", "tv_nsec")],
    );
    add(
        "iovec",
        &["<sys/uio.h>"],
        "struct iovec",
        &[("iov_base", "iov_base"), ("iov_len", "iov_len")],
    );
    for k in ["sockaddr_in", "sock_addr_in"] {
        add(
            k,
            &["<netinet/in.h>"],
            "struct sockaddr_in",
            &[
                ("sin_family", "sin_family"),
                ("sin_port", "sin_port"),
                ("sin_addr", "sin_addr"),
            ],
        );
    }
    for k in ["sockaddr_in6", "sock_addr_in6"] {
        add(
            k,
            &["<netinet/in.h>"],
            "struct sockaddr_in6",
            &[
                ("sin6_family", "sin6_family"),
                ("sin6_port", "sin6_port"),
                ("sin6_flowinfo", "sin6_flowinfo"),
                ("sin6_addr", "sin6_addr"),
                ("sin6_scope_id", "sin6_scope_id"),
            ],
        );
    }
    add(
        "kevent",
        &["<sys/types.h>", "<sys/event.h>", "<sys/time.h>"],
        "struct kevent",
        &[
            ("ident", "ident"),
            ("filter", "filter"),
            ("flags", "flags"),
            ("fflags", "fflags"),
            ("ev_data", "data"),
            ("udata", "udata"),
        ],
    );
    add(
        "msghdr",
        &["<sys/socket.h>"],
        "struct msghdr",
        &[
            ("msg_name", "msg_name"),
            ("msg_namelen", "msg_namelen"),
            ("msg_iov", "msg_iov"),
            ("msg_iovlen", "msg_iovlen"),
            ("msg_control", "msg_control"),
            ("msg_controllen", "msg_controllen"),
            ("msg_flags", "msg_flags"),
        ],
    );
    add(
        "epoll_event",
        &["<sys/epoll.h>"],
        "struct epoll_event",
        &[("events", "events"), ("data", "data")],
    );
    add(
        "io_sqring_offsets",
        &["<linux/io_uring.h>"],
        "struct io_sqring_offsets",
        &[
            ("head", "head"),
            ("tail", "tail"),
            ("ring_mask", "ring_mask"),
            ("ring_entries", "ring_entries"),
            ("flags", "flags"),
            ("dropped", "dropped"),
            ("array", "array"),
        ],
    );
    add(
        "io_cqring_offsets",
        &["<linux/io_uring.h>"],
        "struct io_cqring_offsets",
        &[
            ("head", "head"),
            ("tail", "tail"),
            ("ring_mask", "ring_mask"),
            ("ring_entries", "ring_entries"),
            ("overflow", "overflow"),
            ("cqes", "cqes"),
            ("flags", "flags"),
        ],
    );
    add(
        "io_uring_params",
        &["<linux/io_uring.h>"],
        "struct io_uring_params",
        &[
            ("sq_entries", "sq_entries"),
            ("cq_entries", "cq_entries"),
            ("flags", "flags"),
            ("sq_thread_cpu", "sq_thread_cpu"),
            ("sq_thread_idle", "sq_thread_idle"),
            ("features", "features"),
            ("wq_fd", "wq_fd"),
            ("sq_off", "sq_off"),
            ("cq_off", "cq_off"),
        ],
    );
    add(
        "io_uring_sqe",
        &["<linux/io_uring.h>"],
        "struct io_uring_sqe",
        &[
            ("opcode", "opcode"),
            ("flags", "flags"),
            ("ioprio", "ioprio"),
            ("fd", "fd"),
            ("off", "off"),
            ("addr", "addr"),
            ("len", "len"),
            ("user_data", "user_data"),
        ],
    );
    add(
        "io_uring_cqe",
        &["<linux/io_uring.h>"],
        "struct io_uring_cqe",
        &[("user_data", "user_data"), ("res", "res"), ("flags", "flags")],
    );
    m
}

pub fn load_custom_specs(path: &Path) -> Result<BTreeMap<String, KernelStructSpec>, String> {
    let raw = fs::read_to_string(path).map_err(|e| format!("{e}"))?;
    let val = json::parse(&raw).map_err(|e| format!("{e}"))?;
    let obj = val
        .as_object()
        .ok_or_else(|| format!("{}: expected JSON object", path.display()))?;
    let mut specs = BTreeMap::new();
    for (k, v) in obj {
        let headers = v
            .get("headers")
            .and_then(|x| x.as_array())
            .map(|arr| {
                arr.iter()
                    .filter_map(|s| s.as_str().map(|q| q.to_string()))
                    .collect()
            })
            .unwrap_or_default();
        let preamble = v
            .get("preamble")
            .and_then(|x| x.as_str())
            .map(|s| s.to_string());
        let c_type = v
            .get("c_type")
            .and_then(|x| x.as_str())
            .ok_or_else(|| format!("{}: spec `{k}` missing `c_type`", path.display()))?
            .to_string();
        let fields = v.get("fields").and_then(|x| x.as_object()).map(|entries| {
            entries
                .iter()
                .filter_map(|(fk, fv)| fv.as_str().map(|s| (fk.clone(), s.to_string())))
                .collect::<BTreeMap<_, _>>()
        });
        let allow_overalign = v
            .get("allow_overalign")
            .and_then(|x| x.as_bool())
            .unwrap_or(false);
        specs.insert(
            k.clone(),
            KernelStructSpec {
                headers,
                preamble,
                c_type,
                fields,
                allow_overalign,
            },
        );
    }
    Ok(specs)
}

pub fn normalize_name(name: &str) -> String {
    let base = name.rsplit('.').next().unwrap_or(name).replace('-', "_");
    let chars: Vec<char> = base.chars().collect();
    let mut snake = String::with_capacity(base.len() + 8);
    for (i, &c) in chars.iter().enumerate() {
        if i > 0
            && c.is_ascii_uppercase()
            && (chars[i - 1].is_ascii_lowercase() || chars[i - 1].is_ascii_digit())
        {
            snake.push('_');
        }
        snake.push(c.to_ascii_lowercase());
    }
    for prefix in ["c_", "raw_", "linux_", "darwin_", "kernel_"] {
        if let Some(rest) = snake.strip_prefix(prefix) {
            return rest.to_string();
        }
    }
    snake
}

pub fn resolve_spec<'a>(
    layout_name: &str,
    custom_specs: &'a BTreeMap<String, KernelStructSpec>,
    builtins: &'a BTreeMap<String, KernelStructSpec>,
) -> Option<&'a KernelStructSpec> {
    if let Some(s) = custom_specs.get(layout_name) {
        return Some(s);
    }
    let norm = normalize_name(layout_name);
    if let Some(s) = custom_specs.get(&norm) {
        return Some(s);
    }
    builtins.get(&norm)
}

/// Extract integer constant for global `@sym = ... i64 <val|zeroinitializer>` from LLVM IR.
pub fn extract_ir_const(ir_text: &str, sym: &str) -> Result<u64, String> {
    let needle = format!("@{sym}");
    for line in ir_text.lines() {
        let Some(idx) = line.find(&needle) else {
            continue;
        };
        let after_sym = &line[idx + needle.len()..];
        // Ensure word boundary after symbol name.
        if let Some(next_ch) = after_sym.chars().next() {
            if next_ch.is_ascii_alphanumeric() || next_ch == '_' {
                continue;
            }
        }
        let Some(eq_idx) = after_sym.find('=') else {
            continue;
        };
        let rhs = &after_sym[eq_idx + 1..];
        let tokens: Vec<&str> = rhs.split_whitespace().collect();
        for w in tokens.windows(2) {
            let ty_tok = w[0];
            if let Some(bits) = ty_tok.strip_prefix('i') {
                if !bits.is_empty() && bits.bytes().all(|b| b.is_ascii_digit()) {
                    let val_tok = w[1].trim_end_matches(',');
                    if val_tok == "zeroinitializer" {
                        return Ok(0);
                    }
                    if !val_tok.is_empty() && val_tok.bytes().all(|b| b.is_ascii_digit()) {
                        return val_tok
                            .parse::<u64>()
                            .map_err(|e| format!("invalid integer `{val_tok}` for @{sym}: {e}"));
                    }
                }
            }
        }
    }
    Err(format!(
        "could not extract constant @{sym} from clang LLVM IR"
    ))
}

pub fn probe_c_layout_ir(
    clang_bin: &str,
    spec: &KernelStructSpec,
    field_map: &[(String, String)],
    target: Option<&str>,
    sysroot: Option<&str>,
    include_dirs: &[String],
) -> Result<ProbedLayout, String> {
    let mut lines = vec![
        "#include <stddef.h>".to_string(),
        "#include <stdint.h>".to_string(),
    ];
    for hdr in &spec.headers {
        if hdr.starts_with('<') || hdr.starts_with('"') {
            lines.push(format!("#include {hdr}"));
        } else {
            lines.push(format!("#include \"{hdr}\""));
        }
    }
    if let Some(ref preamble) = spec.preamble {
        if !preamble.is_empty() {
            lines.push(preamble.clone());
        }
    }
    let c_type = &spec.c_type;
    lines.push(format!(
        "const unsigned long long __cinch_abi_size = (unsigned long long)sizeof({c_type});"
    ));
    lines.push(format!(
        "const unsigned long long __cinch_abi_align = (unsigned long long)_Alignof({c_type});"
    ));
    for (idx, (_cinch_field, c_field)) in field_map.iter().enumerate() {
        lines.push(format!(
            "const unsigned long long __cinch_abi_off_{idx} = (unsigned long long)offsetof({c_type}, {c_field});"
        ));
        lines.push(format!(
            "const unsigned long long __cinch_abi_fsz_{idx} = (unsigned long long)sizeof((({c_type} *)0)->{c_field});"
        ));
    }
    let c_src = format!("{}\n", lines.join("\n"));

    let tmp = TempDir::new("cinch_abi_")?;
    let src_path = tmp.path().join("probe.c");
    let ll_path = tmp.path().join("probe.ll");
    fs::write(&src_path, &c_src).map_err(|e| format!("write probe.c: {e}"))?;

    let mut args = vec![
        "-x".to_string(),
        "c".to_string(),
        "-std=c11".to_string(),
        "-S".to_string(),
        "-emit-llvm".to_string(),
        "-O0".to_string(),
        "-o".to_string(),
        ll_path.to_string_lossy().into_owned(),
        src_path.to_string_lossy().into_owned(),
    ];
    if let Some(t) = target {
        args.push(format!("--target={t}"));
    }
    if let Some(sr) = sysroot {
        args.push(format!("--sysroot={sr}"));
    }
    for inc in include_dirs {
        args.push("-I".to_string());
        args.push(inc.clone());
    }

    let proc = run_cmd(clang_bin, &args, None, &[])?;
    if proc.returncode != 0 {
        return Err(format!(
            "clang ABI probe failed for `{c_type}`:\n{}",
            proc.stderr.trim()
        ));
    }
    let ir_text = fs::read_to_string(&ll_path).map_err(|e| format!("read probe.ll: {e}"))?;

    let size = extract_ir_const(&ir_text, "__cinch_abi_size")?;
    let align = extract_ir_const(&ir_text, "__cinch_abi_align")?;
    let mut fields = Vec::with_capacity(field_map.len());
    for (idx, (cinch_field, _)) in field_map.iter().enumerate() {
        let offset = extract_ir_const(&ir_text, &format!("__cinch_abi_off_{idx}"))?;
        let fsize = extract_ir_const(&ir_text, &format!("__cinch_abi_fsz_{idx}"))?;
        fields.push((
            cinch_field.clone(),
            ProbedField {
                offset,
                size: fsize,
            },
        ));
    }
    Ok(ProbedLayout {
        c_type: c_type.clone(),
        size,
        align,
        fields,
    })
}

pub fn verify_cinchif(
    cinchif_path: &Path,
    clang_bin: &str,
    custom_specs: &BTreeMap<String, KernelStructSpec>,
    target: Option<&str>,
    sysroot: Option<&str>,
    include_dirs: &[String],
    require_all_repr_c: bool,
) -> Result<JsonValue, String> {
    let raw = fs::read_to_string(cinchif_path).map_err(|e| format!("{e}"))?;
    let doc = json::parse(&raw).map_err(|e| format!("{e}"))?;
    verify_cinchif_doc(
        &cinchif_path.to_string_lossy(),
        &doc,
        clang_bin,
        custom_specs,
        target,
        sysroot,
        include_dirs,
        require_all_repr_c,
    )
}

pub fn verify_cinchif_doc(
    cinchif_label: &str,
    doc: &JsonValue,
    clang_bin: &str,
    custom_specs: &BTreeMap<String, KernelStructSpec>,
    target: Option<&str>,
    sysroot: Option<&str>,
    include_dirs: &[String],
    require_all_repr_c: bool,
) -> Result<JsonValue, String> {
    let layouts = match doc.get("abi").and_then(|a| a.get("layouts")) {
        None => &[][..],
        Some(v) => v
            .as_array()
            .ok_or_else(|| format!("{cinchif_label}: missing abi.layouts array"))?,
    };
    let builtins = builtin_kernel_structs();

    let mut checked: Vec<JsonValue> = Vec::new();
    let mut skipped: Vec<JsonValue> = Vec::new();
    let mut violations: Vec<JsonValue> = Vec::new();

    for layout in layouts {
        let name = layout.get("type").and_then(|v| v.as_str()).unwrap_or("");
        let repr_str = layout
            .get("repr")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim();
        if !repr_str.to_lowercase().starts_with('c') {
            continue;
        }
        let Some(spec) = resolve_spec(name, custom_specs, &builtins) else {
            if require_all_repr_c {
                violations.push(JsonValue::object(vec![
                    ("type", JsonValue::from(name)),
                    (
                        "reason",
                        JsonValue::from("no C struct ABI spec found for #[repr(C)] layout"),
                    ),
                ]));
            } else {
                skipped.push(JsonValue::from(name));
            }
            continue;
        };

        let cinch_fields_arr = layout
            .get("fields")
            .and_then(|v| v.as_array())
            .unwrap_or(&[]);
        let mut cinch_fields_order: Vec<(String, &JsonValue)> = Vec::new();
        for f in cinch_fields_arr {
            if let Some(fname) = f.get("name").and_then(|v| v.as_str()) {
                cinch_fields_order.push((fname.to_string(), f));
            }
        }

        let mut field_map: Vec<(String, String)> = Vec::new();
        if let Some(ref spec_fields) = spec.fields {
            for (cf_name, _) in &cinch_fields_order {
                let norm_f = cf_name.replace('-', "_");
                if let Some(c_field) = spec_fields.get(cf_name) {
                    field_map.push((cf_name.clone(), c_field.clone()));
                } else if let Some(c_field) = spec_fields.get(&norm_f) {
                    field_map.push((cf_name.clone(), c_field.clone()));
                }
            }
        } else {
            for (cf_name, _) in &cinch_fields_order {
                if !cf_name.starts_with("_pad") && !cf_name.starts_with("pad_") {
                    field_map.push((cf_name.clone(), cf_name.replace('-', "_")));
                }
            }
        }

        let c_layout =
            probe_c_layout_ir(clang_bin, spec, &field_map, target, sysroot, include_dirs)?;

        let mut struct_errors: Vec<String> = Vec::new();
        let layout_size = layout.get("size").and_then(|v| v.as_u64()).unwrap_or(0);
        let layout_align = layout.get("align").and_then(|v| v.as_u64()).unwrap_or(0);

        if layout_size != c_layout.size {
            struct_errors.push(format!(
                "sizeof mismatch: cinch={layout_size} vs clang({})={}",
                c_layout.c_type, c_layout.size
            ));
        }
        if layout_align < c_layout.align
            || (!spec.allow_overalign && layout_align != c_layout.align)
        {
            struct_errors.push(format!(
                "alignof mismatch: cinch={layout_align} vs clang({})={}",
                c_layout.c_type, c_layout.align
            ));
        }
        for (cf_name, expected) in &c_layout.fields {
            if let Some((_, actual)) = cinch_fields_order.iter().find(|(n, _)| n == cf_name) {
                let act_off = actual.get("offset").and_then(|v| v.as_u64()).unwrap_or(0);
                let act_sz = actual.get("size").and_then(|v| v.as_u64()).unwrap_or(0);
                if act_off != expected.offset {
                    struct_errors.push(format!(
                        "offsetof({cf_name}) mismatch: cinch={act_off} vs clang={}",
                        expected.offset
                    ));
                }
                if act_sz != expected.size {
                    struct_errors.push(format!(
                        "sizeof({cf_name}) mismatch: cinch={act_sz} vs clang={}",
                        expected.size
                    ));
                }
            }
        }

        let ok = struct_errors.is_empty();
        checked.push(JsonValue::object(vec![
            ("type", JsonValue::from(name)),
            ("c_type", JsonValue::from(c_layout.c_type.as_str())),
            ("size", JsonValue::from(c_layout.size)),
            ("align", JsonValue::from(c_layout.align)),
            ("fields_checked", JsonValue::from(field_map.len())),
            ("passed", JsonValue::Bool(ok)),
        ]));
        for err in struct_errors {
            violations.push(JsonValue::object(vec![
                ("type", JsonValue::from(name)),
                ("c_type", JsonValue::from(c_layout.c_type.as_str())),
                ("reason", JsonValue::from(err)),
            ]));
        }
    }

    let passed = violations.is_empty();
    let host = format!("{}-{}", host_system_name(), host_machine_name());
    Ok(JsonValue::object(vec![
        ("cinchif", JsonValue::from(cinchif_label)),
        ("host", JsonValue::from(host)),
        ("target", JsonValue::from(target.unwrap_or("host"))),
        ("checked", JsonValue::Array(checked)),
        ("skipped", JsonValue::Array(skipped)),
        ("violations", JsonValue::Array(violations)),
        ("passed", JsonValue::Bool(passed)),
    ]))
}

pub fn print_human_reports(payload: &JsonValue) {
    let Some(reports) = payload.get("reports").and_then(|v| v.as_array()) else {
        return;
    };
    for rep in reports {
        let passed = rep.get("passed").and_then(|v| v.as_bool()).unwrap_or(false);
        let status = if passed { "PASS" } else { "FAIL" };
        let cinchif = rep.get("cinchif").and_then(|v| v.as_str()).unwrap_or("");
        let target = rep.get("target").and_then(|v| v.as_str()).unwrap_or("host");
        let checked = rep
            .get("checked")
            .and_then(|v| v.as_array())
            .map(|a| a.len())
            .unwrap_or(0);
        let skipped = rep
            .get("skipped")
            .and_then(|v| v.as_array())
            .map(|a| a.len())
            .unwrap_or(0);
        let violations = rep
            .get("violations")
            .and_then(|v| v.as_array())
            .unwrap_or(&[]);
        println!(
            "[{status}] {cinchif} (target={target}): checked={checked} skipped={skipped} violations={}",
            violations.len()
        );
        for v in violations {
            let ty = v.get("type").and_then(|x| x.as_str()).unwrap_or("");
            let reason = v.get("reason").and_then(|x| x.as_str()).unwrap_or("");
            println!("  [ABI-MISMATCH] {ty}: {reason}");
        }
    }
}

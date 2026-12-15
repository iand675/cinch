//! `Data.NetIp` integration tests against Go 1.24's `net/netip` reference vectors
//! (`tooling/netip_vectors.go` -> `seed/tests/fixtures/netip-vectors.json`).
mod common;

use serde_json::Value;

/// A Cinch string literal.
fn lit(s: &str) -> String {
    let mut out = String::from("\"");
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\r' => out.push_str("\\r"),
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 || c as u32 == 0x7f => out.push_str(&format!("\\u{{{:x}}}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn cbool(b: bool) -> &'static str {
    if b { "True" } else { "False" }
}

fn opt_str(v: &Value) -> String {
    match v.as_str() {
        Some(s) => format!("(Some {})", lit(s)),
        None => "None".to_string(),
    }
}

fn int_lit(n: i64) -> String {
    if n < 0 {
        format!("(wrapping-sub-i64 0 {})", -n)
    } else {
        n.to_string()
    }
}

fn ord_lit(c: i64) -> &'static str {
    if c < 0 {
        "LT"
    } else if c > 0 {
        "GT"
    } else {
        "EQ"
    }
}

fn run_netip(tag: &str, main_src: &str) -> i32 {
    let dir = common::project(
        tag,
        &[
            ("data/ip-addr.cinch", include_str!("../prelude/data/ip-addr.cinch")),
            ("data/net-ip.cinch", include_str!("../prelude/data/net-ip.cinch")),
            ("Main.cinch", main_src),
        ],
    );
    let code = common::run(&dir, "Main.cinch");
    common::cleanup(&dir);
    code
}

/// Every declaration in `Data.NetIp` has canonical documentation.
#[test]
fn netip_declarations_have_canonical_documentation() {
    common::assert_documented("Data.NetIp", include_str!("../prelude/data/net-ip.cinch"));
}

/// All 105 `Addr` parse, formatting, representation, stepping, zone, binary, and predicate vectors match Go 1.24.
#[test]
fn addrs_match_go_reference() {
    let f: Value = serde_json::from_str(include_str!("fixtures/netip-vectors.json")).unwrap();
    let addrs = f["addrs"].as_array().unwrap();
    assert!(addrs.len() < 200);

    let mut rows = Vec::new();
    for r in addrs {
        let input = lit(r["input"].as_str().unwrap());
        if !r["valid"].as_bool().unwrap() {
            rows.push(format!("check-bad-addr {input}"));
        } else {
            let s = lit(r["string"].as_str().unwrap());
            let exp = lit(r["expanded"].as_str().unwrap());
            let is4 = cbool(r["is4"].as_bool().unwrap_or(false));
            let is6 = cbool(r["is6"].as_bool().unwrap_or(false));
            let is4in6 = cbool(r["is4in6"].as_bool().unwrap_or(false));
            let bit_len = r["bit_len"].as_u64().unwrap();
            let zone = lit(r["zone"].as_str().unwrap_or(""));
            let unmap = lit(r["unmap"].as_str().unwrap());
            let as4 = opt_str(&r["as4_hex"]);
            let as16 = lit(r["as16_hex"].as_str().unwrap());
            let as_slice = lit(r["as_slice_hex"].as_str().unwrap());
            let mbin = lit(r["marshal_bin_hex"].as_str().unwrap());
            let next = opt_str(&r["next"]);
            let prev = opt_str(&r["prev"]);
            let p_unspec = cbool(r["is_unspecified"].as_bool().unwrap_or(false));
            let p_loop = cbool(r["is_loopback"].as_bool().unwrap_or(false));
            let p_mc = cbool(r["is_multicast"].as_bool().unwrap_or(false));
            let p_ifmc = cbool(r["is_if_local_mc"].as_bool().unwrap_or(false));
            let p_llmc = cbool(r["is_link_local_mc"].as_bool().unwrap_or(false));
            let p_lluc = cbool(r["is_link_local_uc"].as_bool().unwrap_or(false));
            let p_guc = cbool(r["is_global_unicast"].as_bool().unwrap_or(false));
            let p_priv = cbool(r["is_private"].as_bool().unwrap_or(false));
            let wz_eth0 = lit(r["with_zone_eth0"].as_str().unwrap());
            let wz_empty = lit(r["with_zone_empty"].as_str().unwrap());
            rows.push(format!(
                "check-addr {input} {s} {exp} {is4} {is6} {is4in6} {bit_len} {zone} {unmap} {as4} {as16} {as_slice} {mbin} {next} {prev} {p_unspec} {p_loop} {p_mc} {p_ifmc} {p_llmc} {p_lluc} {p_guc} {p_priv} {wz_eth0} {wz_empty}"
            ));
        }
    }

    let main = common::cinch_corpus::fill(&common::cinch_corpus::source("lib_netip", "addrs_match_go_reference"), &[("COMMON_HELPERS", &(common_helpers_src()).to_string()), ("_p0", &(rows.join(",\n    ")).to_string())]);

    assert_eq!(
        run_netip("netip_addrs", &main),
        200,
        "exit status is the first failing addr row; 200 means all {} rows passed",
        rows.len()
    );
}

/// All 26 `Addr.Compare`, 32 `AddrPort`, and 11 `AddrPort.Compare` vectors match Go 1.24.
#[test]
fn comparisons_and_addrports_match_go_reference() {
    let f: Value = serde_json::from_str(include_str!("fixtures/netip-vectors.json")).unwrap();
    let mut rows = Vec::new();

    for r in f["compare_addr"].as_array().unwrap() {
        rows.push(format!(
            "check-cmp-addr {} {} {}",
            lit(r["a"].as_str().unwrap()),
            lit(r["b"].as_str().unwrap()),
            ord_lit(r["cmp"].as_i64().unwrap())
        ));
    }

    for r in f["addr_ports"].as_array().unwrap() {
        let input = lit(r["input"].as_str().unwrap());
        if !r["valid"].as_bool().unwrap() {
            rows.push(format!("check-bad-ap {input}"));
        } else {
            rows.push(format!(
                "check-ap {input} {} {} {} {}",
                lit(r["string"].as_str().unwrap()),
                lit(r["addr"].as_str().unwrap()),
                r["port"].as_u64().unwrap_or(0),
                lit(r["marshal_bin_hex"].as_str().unwrap())
            ));
        }
    }

    for r in f["compare_addr_port"].as_array().unwrap() {
        rows.push(format!(
            "check-cmp-ap {} {} {}",
            lit(r["a"].as_str().unwrap()),
            lit(r["b"].as_str().unwrap()),
            ord_lit(r["cmp"].as_i64().unwrap())
        ));
    }

    assert!(rows.len() < 200);

    let main = common::cinch_corpus::fill(&common::cinch_corpus::source("lib_netip", "comparisons_and_addrports_match_go_reference"), &[("COMMON_HELPERS", &(common_helpers_src()).to_string()), ("_p0", &(rows.join(",\n    ")).to_string())]);

    assert_eq!(
        run_netip("netip_cmp_ap", &main),
        200,
        "exit status is the first failing compare/AddrPort row; 200 means all {} rows passed",
        rows.len()
    );
}

/// All 30 `Prefix`, 16 `Addr.Prefix`, 23 `Contains`, and 15 `Overlaps` vectors match Go 1.24,
/// plus `Prefix` ordering/hashing, well-known constants, direct constructors, binary errors, and `Data.IpAddr` interop.
#[test]
fn prefixes_and_interop_match_go_reference() {
    let f: Value = serde_json::from_str(include_str!("fixtures/netip-vectors.json")).unwrap();
    let mut rows = Vec::new();

    for r in f["prefixes"].as_array().unwrap() {
        let input = lit(r["input"].as_str().unwrap());
        if !r["valid"].as_bool().unwrap() {
            rows.push(format!("check-bad-prefix {input}"));
        } else {
            rows.push(format!(
                "check-prefix {input} {} {} {} {} {} {}",
                lit(r["string"].as_str().unwrap()),
                lit(r["addr"].as_str().unwrap()),
                r["bits"].as_u64().unwrap_or(0),
                cbool(r["is_single_ip"].as_bool().unwrap_or(false)),
                lit(r["masked"].as_str().unwrap()),
                lit(r["marshal_bin_hex"].as_str().unwrap())
            ));
        }
    }

    for r in f["addr_prefixes"].as_array().unwrap() {
        let addr = lit(r["addr"].as_str().unwrap());
        let bits = int_lit(r["bits"].as_i64().unwrap());
        if !r["valid"].as_bool().unwrap() {
            rows.push(format!("check-bad-addr-prefix {addr} {bits}"));
        } else {
            rows.push(format!(
                "check-addr-prefix {addr} {bits} {}",
                lit(r["result"].as_str().unwrap())
            ));
        }
    }

    for r in f["contains"].as_array().unwrap() {
        rows.push(format!(
            "check-contains {} {} {}",
            lit(r["prefix"].as_str().unwrap()),
            lit(r["addr"].as_str().unwrap()),
            cbool(r["contains"].as_bool().unwrap())
        ));
    }

    for r in f["overlaps"].as_array().unwrap() {
        rows.push(format!(
            "check-overlaps {} {} {}",
            lit(r["a"].as_str().unwrap()),
            lit(r["b"].as_str().unwrap()),
            cbool(r["overlaps"].as_bool().unwrap())
        ));
    }

    // Extra unit checks for constants, constructors, prefix ordering, binary errors, and Data.IpAddr interop.
    rows.push("check-constants".to_string());
    rows.push("check-constructors".to_string());
    rows.push("check-prefix-order".to_string());
    rows.push("check-ipaddr-interop".to_string());
    rows.push("check-binary-errors".to_string());

    assert!(rows.len() < 200);

    let main = common::cinch_corpus::fill(&common::cinch_corpus::source("lib_netip", "prefixes_and_interop_match_go_reference"), &[("COMMON_HELPERS", &(common_helpers_src()).to_string()), ("_p0", &(rows.join(",\n    ")).to_string())]);

    assert_eq!(
        run_netip("netip_prefixes", &main),
        200,
        "exit status is the first failing prefix/interop row; 200 means all {} rows passed",
        rows.len()
    );
}

fn common_helpers_src() -> &'static str {
    common::cinch_corpus::source("lib_netip", "common_helpers")
}

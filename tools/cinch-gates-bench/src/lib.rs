pub mod engine_bench;
pub mod formal_gates;
pub mod http_conformance;
pub mod json;
pub mod kernel_abi;
pub mod tcb;
pub mod util;

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    #[test]
    fn json_parse_and_roundtrip() {
        let raw = r#"{
          "name": "cinch\n\"esc\"\u0041\uD83D\uDE80",
          "ok": true,
          "none": null,
          "int": -42,
          "big": 18446744073709551600,
          "flt": 3.1415,
          "arr": [1, 2, {"nested": false}]
        }"#;
        let val = json::parse(raw).expect("parse valid json");
        assert_eq!(val.get("name").and_then(|v| v.as_str()), Some("cinch\n\"esc\"A🚀"));
        assert_eq!(val.get("ok").and_then(|v| v.as_bool()), Some(true));
        assert!(val.get("none").unwrap().is_null());
        assert_eq!(val.get("int").and_then(|v| v.as_i64()), Some(-42));
        assert_eq!(
            val.get("big").and_then(|v| v.as_u64()),
            Some(18446744073709551600u64)
        );
        assert!((val.get("flt").and_then(|v| v.as_f64()).unwrap() - 3.1415).abs() < 1e-9);

        let pretty = val.to_string_pretty();
        let reparsed = json::parse(&pretty).expect("reparse pretty json");
        assert_eq!(val, reparsed);
        assert!(json::parse("{bad}").is_err());
        assert!(json::parse("[1, 2,]").is_err());
    }

    #[test]
    fn tcb_allowlist_pass_fail_and_strict_jpl() {
        let allowlist = vec![
            tcb::AllowlistEntry {
                module: Some("Prim.Sys.Linux".into()),
                name: Some("linux-io-uring-setup".into()),
                name_prefix: None,
            },
            tcb::AllowlistEntry {
                module: Some("Prim.Atomic".into()),
                name: None,
                name_prefix: Some("".into()),
            },
        ];

        // 1. Pass case: allowlisted assumed prim + kernel-cert prim under --strict-jpl
        let good = json::parse(
            r#"{
              "entry": "Good",
              "prims": [
                {"module": "Prim.Sys.Linux", "name": "linux-io-uring-setup", "tier": "assumed", "receipts": [{"tier": "assumed"}]},
                {"module": "Prim.Atomic", "name": "atomic-fence-seqcst", "tier": "assumed", "receipts": [{"tier": "assumed"}]},
                {"module": "Simd.Shuffle", "name": "simd-u8x16-shuffle", "tier": "verified", "receipts": [{"tier": "kernel-cert"}]}
              ]
            }"#,
        )
        .unwrap();
        let rep_good = tcb::audit_manifest_doc("Good.manifest.json", &good, &allowlist, true).unwrap();
        assert_eq!(rep_good.get("passed").and_then(|v| v.as_bool()), Some(true));
        assert_eq!(
            rep_good
                .get("assumed_allowed")
                .and_then(|v| v.as_array())
                .map(|a| a.len()),
            Some(2)
        );

        // 2. Fail case: rogue unallowlisted assumed prim
        let bad = json::parse(
            r#"{
              "entry": "Bad",
              "prims": [
                {"module": "Rogue.Mod", "name": "backdoor", "tier": "assumed", "receipts": [{"tier": "assumed"}]}
              ]
            }"#,
        )
        .unwrap();
        let rep_bad = tcb::audit_manifest_doc("Bad.manifest.json", &bad, &allowlist, false).unwrap();
        assert_eq!(rep_bad.get("passed").and_then(|v| v.as_bool()), Some(false));
        assert_eq!(
            rep_bad
                .get("violations")
                .and_then(|v| v.as_array())
                .map(|a| a.len()),
            Some(1)
        );

        // 3. Fail case under --strict-jpl: non-kernel receipt tier
        let weak_cert = json::parse(
            r#"{
              "entry": "Weak",
              "prims": [
                {"module": "Math.Fast", "name": "fast-add", "tier": "verified", "receipts": [{"tier": "trusted-smt"}]}
              ]
            }"#,
        )
        .unwrap();
        let rep_weak_lax =
            tcb::audit_manifest_doc("Weak.manifest.json", &weak_cert, &allowlist, false).unwrap();
        assert_eq!(
            rep_weak_lax.get("passed").and_then(|v| v.as_bool()),
            Some(true)
        );
        let rep_weak_strict =
            tcb::audit_manifest_doc("Weak.manifest.json", &weak_cert, &allowlist, true).unwrap();
        assert_eq!(
            rep_weak_strict.get("passed").and_then(|v| v.as_bool()),
            Some(false)
        );
    }

    #[test]
    fn kernel_abi_name_normalization_ir_extract_and_clang_check() {
        assert_eq!(kernel_abi::normalize_name("Prim.Sys.Io.Darwin.DarwinKevent"), "kevent");
        assert_eq!(kernel_abi::normalize_name("SockAddrIn"), "sock_addr_in");
        assert_eq!(kernel_abi::normalize_name("IoUringSqe"), "io_uring_sqe");
        assert_eq!(kernel_abi::normalize_name("Timespec"), "timespec");

        let ir = r#"
@__cinch_abi_size = constant i64 16, align 8
@__cinch_abi_align = dso_local constant i64 8, align 8
@__cinch_abi_off_0 = constant i64 zeroinitializer, align 8
@__cinch_abi_off_1 = global i64 8, align 8
"#;
        assert_eq!(kernel_abi::extract_ir_const(ir, "__cinch_abi_size").unwrap(), 16);
        assert_eq!(kernel_abi::extract_ir_const(ir, "__cinch_abi_align").unwrap(), 8);
        assert_eq!(kernel_abi::extract_ir_const(ir, "__cinch_abi_off_0").unwrap(), 0);
        assert_eq!(kernel_abi::extract_ir_const(ir, "__cinch_abi_off_1").unwrap(), 8);
        assert!(kernel_abi::extract_ir_const(ir, "__cinch_abi_missing").is_err());

        // Live clang probe against host `<time.h>` `struct timespec`
        let clang = util::which("clang")
            .map(|p| p.to_string_lossy().into_owned())
            .unwrap_or_else(|| "clang".to_string());
        let custom = BTreeMap::new();
        let good_doc = json::parse(
            r#"{
              "abi": {
                "layouts": [
                  {
                    "type": "Timespec",
                    "repr": "C",
                    "size": 16,
                    "align": 8,
                    "fields": [
                      {"name": "tv_sec", "offset": 0, "size": 8, "align": 8},
                      {"name": "tv_nsec", "offset": 8, "size": 8, "align": 8}
                    ]
                  }
                ]
              }
            }"#,
        )
        .unwrap();
        let rep_ok = kernel_abi::verify_cinchif_doc(
            "good.cinchif",
            &good_doc,
            &clang,
            &custom,
            None,
            None,
            &[],
            true,
        )
        .expect("clang verify good timespec");
        assert_eq!(rep_ok.get("passed").and_then(|v| v.as_bool()), Some(true));

        let bad_doc = json::parse(
            r#"{
              "abi": {
                "layouts": [
                  {
                    "type": "Timespec",
                    "repr": "C",
                    "size": 16,
                    "align": 8,
                    "fields": [
                      {"name": "tv_sec", "offset": 0, "size": 8, "align": 8},
                      {"name": "tv_nsec", "offset": 12, "size": 8, "align": 8}
                    ]
                  }
                ]
              }
            }"#,
        )
        .unwrap();
        let rep_bad = kernel_abi::verify_cinchif_doc(
            "bad.cinchif",
            &bad_doc,
            &clang,
            &custom,
            None,
            None,
            &[],
            true,
        )
        .expect("clang verify bad timespec");
        assert_eq!(rep_bad.get("passed").and_then(|v| v.as_bool()), Some(false));
        assert_eq!(
            rep_bad
                .get("violations")
                .and_then(|v| v.as_array())
                .map(|a| a.len()),
            Some(1)
        );
    }

    #[test]
    fn baseline_comparison_pass_regression_and_invariant_detection() {
        let baseline = json::parse(
            r#"{
              "wave1_microbenchmarks": {
                "slab_alloc_free": {
                  "ops_per_sec": 300000000.0,
                  "max_regression_pct": 20.0
                },
                "simd_crc32c_4k": {
                  "ops_per_sec": 2500000.0,
                  "gb_per_sec": 10.0,
                  "max_regression_pct": 15.0
                }
              },
              "wave2_6_microbenchmarks": {}
            }"#,
        )
        .unwrap();

        // 1. Passing report (within threshold, zero allocs/atomic_rc)
        let current_ok = json::parse(
            r#"{
              "microbenchmarks": {
                "metrics": [
                  {"metric": "slab_alloc_free", "ops_per_sec": 290000000.0, "allocs": 0, "atomic_rc": 0},
                  {"metric": "simd_crc32c_4k", "ops_per_sec": 2600000.0, "gb_per_sec": 10.5, "allocs": 0, "atomic_rc": 0}
                ]
              }
            }"#,
        )
        .unwrap();
        let res_ok = engine_bench::compare_reports(&current_ok, &baseline, 20.0);
        assert_eq!(res_ok.get("passed").and_then(|v| v.as_bool()), Some(true));

        // 2. Throughput regression (> 15% drop on simd_crc32c_4k)
        let current_reg = json::parse(
            r#"{
              "microbenchmarks": {
                "metrics": [
                  {"metric": "slab_alloc_free", "ops_per_sec": 300000000.0, "allocs": 0, "atomic_rc": 0},
                  {"metric": "simd_crc32c_4k", "ops_per_sec": 1500000.0, "gb_per_sec": 7.0, "allocs": 0, "atomic_rc": 0}
                ]
              }
            }"#,
        )
        .unwrap();
        let res_reg = engine_bench::compare_reports(&current_reg, &baseline, 20.0);
        assert_eq!(res_reg.get("passed").and_then(|v| v.as_bool()), Some(false));
        assert_eq!(
            res_reg
                .get("throughput_regressions")
                .and_then(|v| v.as_array())
                .map(|a| a.len()),
            Some(1)
        );

        // 3. Zero-alloc invariant violation
        let current_inv = json::parse(
            r#"{
              "microbenchmarks": {
                "metrics": [
                  {"metric": "slab_alloc_free", "ops_per_sec": 350000000.0, "allocs": 1, "atomic_rc": 0},
                  {"metric": "simd_crc32c_4k", "ops_per_sec": 2600000.0, "gb_per_sec": 10.5, "allocs": 0, "atomic_rc": 0}
                ]
              }
            }"#,
        )
        .unwrap();
        let res_inv = engine_bench::compare_reports(&current_inv, &baseline, 20.0);
        assert_eq!(res_inv.get("passed").and_then(|v| v.as_bool()), Some(false));
        assert_eq!(
            res_inv
                .get("invariant_failures")
                .and_then(|v| v.as_array())
                .map(|a| a.len()),
            Some(1)
        );
    }
}

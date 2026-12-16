//! End-to-end integration tests for Cinch's data-parallel array system,
//! Typed Array IR fusion, shape-indexed views, callback forwarding (`Kernel`),
//! `.cinchif` kernel metadata, and Apple Metal GPU resident pipelines.

mod common;

use std::process::Command;

const SOURCES: &[(&str, &str)] = &[
    ("data/array.cinch", include_str!("../prelude/data/array.cinch")),
    ("data/array/packed.cinch", include_str!("../prelude/data/array/packed.cinch")),
    ("data/tensor.cinch", include_str!("../prelude/data/tensor.cinch")),
    ("data/columnar.cinch", include_str!("../prelude/data/columnar.cinch")),
    ("data/array/compute.cinch", include_str!("../prelude/data/array/compute.cinch")),
    ("data/device.cinch", include_str!("../prelude/data/device.cinch")),
];

fn run_cinch(tag: &str, extra_modules: &[(&str, &str)], main_src: &str) {
    let mut sources = SOURCES.to_vec();
    sources.extend_from_slice(extra_modules);
    sources.push(("Main.cinch", main_src));
    let dir = common::project(tag, &sources);
    let exe = common::build(&dir, "Main.cinch", "program").expect("build data-parallel program");
    let out = Command::new(&exe)
        .env("CINCH_RC_DEBUG", "1")
        .env("CINCH_LEAK_CHECK", "1")
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&out.stderr);
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert_eq!(
        out.status.code(),
        Some(0),
        "tag={tag}\nstdout:\n{stdout}\nstderr:\n{stderr}\ndir: {}",
        dir.display()
    );
    common::cleanup(&dir);
}

#[test]
fn shape_indexed_views_zero_copy_transpose_fin_and_sigma_filter() {
    run_cinch(
        "dpa_views",
        &[],
        common::cinch_corpus::source("data_parallel_arrays", "shape_indexed_views_zero_copy_transpose_fin_and_sigma_filter"),
    );
}

#[test]
fn shape_mismatch_in_dot_product_is_rejected_at_compile_time() {
    let main_src = common::cinch_corpus::source("data_parallel_arrays", "shape_mismatch_in_dot_product_is_rejected_at_compile_time");
    let mut sources = SOURCES.to_vec();
    sources.push(("Main.cinch", main_src));
    let dir = common::project("dpa_shape_mismatch", &sources);
    let err = common::check(&dir, "Main.cinch").expect_err("mismatched static dimensions must fail typecheck");
    assert!(
        err.contains("3") || err.contains("4") || err.contains("mismatch") || err.contains("unify"),
        "unexpected error: {err}"
    );
    common::cleanup(&dir);
}

#[test]
fn producer_consumer_fusion_through_imported_helper_eliminates_allocation() {
    let helper_src = common::cinch_corpus::source("data_parallel_arrays", "producer_consumer_fusion_through_imported_helper_eliminates_allocation");
    let main_src = common::cinch_corpus::source("data_parallel_arrays", "producer_consumer_fusion_through_imported_helper_eliminates_allocation_2");
    let mut sources = SOURCES.to_vec();
    sources.push(("VecOps.cinch", helper_src));
    sources.push(("Main.cinch", main_src));
    let dir = common::project("dpa_fusion_helper", &sources);
    let ir_out = dir.join("fused.ll");
    let report_out = dir.join("array-report.json");
    let mut opts = cinch::driver::DriverOptions::default();
    opts.array_report_out = Some(report_out.clone());
    cinch::driver::driver_opts(
        cinch::driver::Mode::EmitIr,
        &dir.join("Main.cinch"),
        Some(&ir_out),
        &opts,
    )
    .expect("emit fused IR");

    let report_json = std::fs::read_to_string(&report_out).expect("read array report JSON");
    assert!(
        report_json.contains("\"fused_op\":\"arrayDotF32\""),
        "expected dot fusion in report: {report_json}"
    );
    assert!(
        report_json.contains("eliminated_allocation") && report_json.contains("4 * n bytes"),
        "expected eliminated allocation in report: {report_json}"
    );
    assert!(
        report_json.contains("f32-add-exact-tree"),
        "expected numerical mode in report: {report_json}"
    );
    let ir = std::fs::read_to_string(&ir_out).expect("read LLVM IR");
    assert!(ir.contains("@cinch_array_dot_f32"), "fused IR must call @cinch_array_dot_f32");
    assert!(
        !ir.contains("call i64 @cinch_array_zip_binop_f32("),
        "fused IR must not allocate intermediate product vector via @cinch_array_zip_binop_f32"
    );

    // Also build and run to verify exact runtime result + zero leaks!
    let exe = common::build(&dir, "Main.cinch", "fused_prog").expect("build fused program");
    let out = Command::new(&exe)
        .env("CINCH_RC_DEBUG", "1")
        .env("CINCH_LEAK_CHECK", "1")
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(0), "{}", String::from_utf8_lossy(&out.stderr));
    common::cleanup(&dir);
}

#[test]
fn radix_sort_spmv_scan_scatter_and_reference_agreement() {
    run_cinch(
        "dpa_algorithms",
        &[],
        common::cinch_corpus::source("data_parallel_arrays", "radix_sort_spmv_scan_scatter_and_reference_agreement"),
    );
}

#[test]
fn callback_forwarding_with_kernel_evidence_and_cinchif_metadata() {
    let lib_src = common::cinch_corpus::source("data_parallel_arrays", "callback_forwarding_with_kernel_evidence_and_cinchif_metadata");
    let main_src = common::cinch_corpus::source("data_parallel_arrays", "callback_forwarding_with_kernel_evidence_and_cinchif_metadata_2");
    let mut sources = SOURCES.to_vec();
    sources.push(("ParLib.cinch", lib_src));
    sources.push(("Main.cinch", main_src));
    let dir = common::project("dpa_kernel_forward", &sources);
    let exe = common::build(&dir, "Main.cinch", "kforward").expect("build callback-forwarding program");
    let obj = dir.join("parlib.o");
    common::drive(cinch::driver::Mode::EmitObject, &dir, "ParLib.cinch", Some(obj.clone()))
        .expect("emit ParLib object");
    let iface_text = common::object_metadata(&obj);
    assert!(
        iface_text.contains("\\\"kernel\\\"") || iface_text.contains("\"kernel\""),
        "expected kernel eligibility in ParLib .cinchif metadata:\n{iface_text}"
    );
    assert!(
        iface_text.contains("cpu_parallel"),
        "expected cpu_parallel in ParLib .cinchif metadata:\n{iface_text}"
    );
    let out = Command::new(&exe)
        .env("CINCH_RC_DEBUG", "1")
        .env("CINCH_LEAK_CHECK", "1")
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(0), "{}", String::from_utf8_lossy(&out.stderr));
    common::cleanup(&dir);
}

#[test]
fn required_metal_target_diagnoses_unsupported_ops_at_compile_time() {
    let main_src = common::cinch_corpus::source("data_parallel_arrays", "required_metal_target_diagnoses_unsupported_ops_at_compile_time");
    let mut sources = SOURCES.to_vec();
    sources.push(("Main.cinch", main_src));
    let dir = common::project("dpa_gpu_refusal", &sources);
    let mut opts = cinch::driver::DriverOptions::default();
    opts.array_target = Some("metal-required".to_string());
    let err = cinch::driver::driver_opts(
        cinch::driver::Mode::EmitIr,
        &dir.join("Main.cinch"),
        Some(&dir.join("out.ll")),
        &opts,
    )
    .expect_err("metal-required target must reject ordered foldl at compile time");
    let msg = err.to_string();
    assert!(
        msg.contains("arrayFoldlF32") && msg.contains("Metal"),
        "expected specific GPU refusal diagnostic, got: {msg}"
    );
    common::cleanup(&dir);
}

#[cfg(target_os = "macos")]
#[test]
fn metal_gpu_resident_stencil_histogram_pipeline_in_idiomatic_cinch() {
    run_cinch(
        "dpa_metal_pipeline",
        &[],
        common::cinch_corpus::source("data_parallel_arrays", "metal_gpu_resident_stencil_histogram_pipeline_in_idiomatic_cinch"),
    );
}

#[test]
fn self_hosted_compiler_packed_execution_and_cross_module_fusion() {
    let dir = common::project("dpa_self_hosted_fusion", &[
        ("cinch/check.cinch", include_str!("../../compiler/cinch/check.cinch")),
        ("cinch/runtime-ir.cinch", include_str!("../../compiler/cinch/runtime-ir.cinch")),
        ("cinch/resolve.cinch", include_str!("../../compiler/cinch/resolve.cinch")),
        ("cinch/contracts.cinch", include_str!("../../compiler/cinch/contracts.cinch")),
        ("cinch/load.cinch", include_str!("../../compiler/cinch/load.cinch")),
        ("cinch/inputs.cinch", include_str!("../../compiler/cinch/inputs.cinch")),
        ("cinch/interface.cinch", include_str!("../../compiler/cinch/interface.cinch")),
        ("Main.cinch", include_str!("../../compiler/programs/Run.RuntimeIr.cinch")),
    ]);
    // Produce Data.Core.cinchif and interfaces.json for the self-hosted compiler.
    let fixities = cinch::parser::FixityTable::new();
    let tables = std::collections::HashMap::new();
    let prelude_source = "\n";
    let core_source = include_str!("../prelude/data/core.cinch");
    let dummy_main = common::cinch_corpus::source("data_parallel_arrays", "self_hosted_compiler_packed_execution_and_cross_module_fusion_2");
    let prelude = cinch::driver::parse_source(prelude_source, "Prelude.cinch", &fixities, &tables).unwrap();
    let core = cinch::driver::parse_source(core_source, "data/core.cinch", &fixities, &tables).unwrap();
    let entry = cinch::driver::parse_source(dummy_main, "Main.cinch", &fixities, &tables).unwrap();
    let hashes = [
        ("Prelude".into(), cinch::interface::content_hash(prelude_source)),
        ("Data.Core".into(), cinch::interface::content_hash(core_source)),
        ("Main".into(), cinch::interface::content_hash(dummy_main)),
    ].into_iter().collect();
    let (_, interfaces, _, _) = cinch::check::check_program_multi_full(
        &prelude.modules,
        &[core.modules, entry.modules].concat(),
        &hashes,
        &cinch::check::StagingCx::default(),
        &[],
        &cinch::core::TargetProfile::native(),
    ).expect("check Data.Core interfaces");
    let mut rows = Vec::new();
    for iface in interfaces.into_iter().filter(|i| i.module != "Main") {
        let path = dir.join(format!("{}.cinchif", iface.module));
        std::fs::write(&path, iface.to_json()).unwrap();
        rows.push(format!(
            "[{},{},{}]",
            serde_json::to_string(&iface.module).unwrap(),
            serde_json::to_string(&iface.iface_hash()).unwrap(),
            serde_json::to_string(&path.display().to_string()).unwrap(),
        ));
    }
    rows.sort();
    std::fs::write(
        dir.join("interfaces.json"),
        format!("{{\"schema\":1,\"interfaces\":[{}]}}", rows.join(",")),
    ).unwrap();

    let compiler = common::build(&dir, "Main.cinch", "self-hosted-array-compiler")
        .expect("build self-hosted Cinch array compiler");

    let input_src = common::cinch_corpus::source("data_parallel_arrays", "self_hosted_compiler_packed_execution_and_cross_module_fusion");
    std::fs::write(dir.join("input.source"), input_src).unwrap();
    let run = Command::new(&compiler).current_dir(&dir).output().unwrap();
    let status = common::read_output(&dir, "output.status");
    let diags = common::read_output(&dir, "output.diagnostics");
    assert_eq!(run.status.code(), Some(0), "self-hosted compiler exit: {}", String::from_utf8_lossy(&run.stderr));
    assert_eq!(status, "0", "self-hosted compiler diagnostics:\n{diags}");

    let ir = common::read_output(&dir, "output.ll");
    assert!(
        ir.contains("call i64 @cinch_array_tabulate_packed"),
        "expected direct packed tabulate call in self-hosted LLVM IR"
    );
    assert!(
        ir.contains(common::cinch_corpus::source("data_parallel_arrays", "self_hosted_compiler_packed_execution_and_cross_module_fusion_3")),
        "expected cross-module fusion comment in self-hosted LLVM IR"
    );
    assert!(
        ir.contains("call i64 @cinch_array_dot_i32"),
        "expected fused @cinch_array_dot_i32 call in self-hosted LLVM IR"
    );
    assert!(
        !ir.contains("call i64 @cinch_array_zip_binop_i32"),
        "expected intermediate @cinch_array_zip_binop_i32 allocation to be eliminated in self-hosted LLVM IR"
    );

    let exe = dir.join("self_hosted_fused_bin");
    let runtime = common::host_runtime_archive();
    let linked = Command::new(std::env::var("CINCH_CLANG").unwrap_or_else(|_| "clang".into()))
        .arg(dir.join("output.ll"))
        .arg(&runtime)
        .args(["-lpthread", "-ldl", "-lm", "-o"])
        .arg(&exe)
        .output()
        .unwrap();
    assert!(linked.status.success(), "link self-hosted IR: {}", String::from_utf8_lossy(&linked.stderr));

    let exec = Command::new(&exe)
        .env("CINCH_LEAK_CHECK", "1")
        .env("CINCH_RC_DEBUG", "1")
        .output()
        .unwrap();
    assert_eq!(exec.status.code(), Some(0), "run self-hosted fused binary: {}", String::from_utf8_lossy(&exec.stderr));
    assert!(
        String::from_utf8_lossy(&exec.stderr).split_whitespace().any(|w| w == "leaked=0"),
        "leak check failed: {}",
        String::from_utf8_lossy(&exec.stderr)
    );
    common::cleanup(&dir);
}

#[test]
fn all_futhark_equivalent_targets_emit_kernels_and_diagnose_gpu_blockers() {
    let ok_src = common::cinch_corpus::source("data_parallel_arrays", "all_futhark_equivalent_targets_emit_kernels_and_diagnose_gpu_blockers");
    let mut sources = SOURCES.to_vec();
    sources.push(("Main.cinch", ok_src));
    let dir = common::project("dp_futhark_targets", &sources);

    for (target, expect_lang, expect_snippet) in [
        ("opencl-required", "OpenCL C", "__kernel void"),
        ("cuda-required", "CUDA C++", "__global__ void"),
        ("hip-required", "HIP C++", "hipBlockIdx_x"),
        ("ispc", "ISPC", common::cinch_corpus::source("data_parallel_arrays", "all_futhark_equivalent_targets_emit_kernels_and_diagnose_gpu_blockers_3")),
        ("python", "Python", "def cinch_py_"),
        ("pyopencl", "OpenCL C", "__kernel void"),
        ("wasm", "WebAssembly", "wasm-seq-coop"),
        ("wasm-multicore", "WebAssembly", "wasm-threads-sab"),
    ] {
        let rep_path = dir.join(format!("rep_{target}.json"));
        let kern_path = dir.join(format!("kern_{target}.txt"));
        let mut opts = cinch::driver::DriverOptions::default();
        opts.array_target = Some(target.to_string());
        opts.array_report_out = Some(rep_path.clone());
        opts.array_kernels_out = Some(kern_path.clone());
        cinch::driver::driver_opts(
            cinch::driver::Mode::EmitIr,
            &dir.join("Main.cinch"),
            Some(&dir.join(format!("out_{target}.ll"))),
            &opts,
        )
        .unwrap_or_else(|e| panic!("target {target} failed: {e}"));
        let rep = std::fs::read_to_string(&rep_path).unwrap();
        let kerns = std::fs::read_to_string(&kern_path).unwrap();
        assert!(rep.contains(&format!("\"kernel_language\":\"{expect_lang}\"")), "{target}: {rep}");
        assert!(kerns.contains(expect_snippet), "{target}: missing '{expect_snippet}' in:\n{kerns}");
    }
    common::cleanup(&dir);

    // Required GPU targets (opencl-required, cuda-required, hip-required) MUST reject sequential foldl!
    let bad_src = common::cinch_corpus::source("data_parallel_arrays", "all_futhark_equivalent_targets_emit_kernels_and_diagnose_gpu_blockers_2");
    let mut bad_sources = SOURCES.to_vec();
    bad_sources.push(("Main.cinch", bad_src));
    let bad_dir = common::project("dp_futhark_bad_gpu", &bad_sources);
    for req_target in ["opencl-required", "cuda-required", "hip-required"] {
        let mut opts = cinch::driver::DriverOptions::default();
        opts.array_target = Some(req_target.to_string());
        let err = cinch::driver::driver_opts(
            cinch::driver::Mode::EmitIr,
            &bad_dir.join("Main.cinch"),
            Some(&bad_dir.join("bad.ll")),
            &opts,
        )
        .expect_err(&format!("{req_target} should reject array-foldl-f32"));
        let msg = format!("{err}");
        assert!(
            msg.contains("rejected unsupported kernel operations") && msg.contains("ordered sequential fold"),
            "{req_target} unexpected error: {msg}"
        );
    }
    common::cleanup(&bad_dir);
}

#[cfg(target_os = "macos")]
#[test]
fn cinch_program_runs_live_on_opencl_ispc_seq_and_handles_missing_cuda_hip() {
    run_cinch(
        "dp_live_multi_backends",
        &[],
        common::cinch_corpus::source("data_parallel_arrays", "cinch_program_runs_live_on_opencl_ispc_seq_and_handles_missing_cuda_hip"),
    );
}

#[test]
fn webgpu_wasm_backend_wgsl_codegen_diagnostics_and_bridge() {
    let src = common::cinch_corpus::source("data_parallel_arrays", "webgpu_wasm_backend_wgsl_codegen_diagnostics_and_bridge");
    let mut sources = SOURCES.to_vec();
    sources.push(("Main.cinch", src));
    let dir = common::project("dp_webgpu_wasm", &sources);

    // 1. Emit WGSL shaders + JSON report via `--array-target=webgpu`
    let rep_path = dir.join("webgpu.json");
    let wgsl_path = dir.join("kernels.wgsl");
    let mut opts = cinch::driver::DriverOptions::default();
    opts.array_target = Some("webgpu".to_string());
    opts.array_report_out = Some(rep_path.clone());
    opts.array_kernels_out = Some(wgsl_path.clone());
    cinch::driver::driver_opts(
        cinch::driver::Mode::EmitIr,
        &dir.join("Main.cinch"),
        Some(&dir.join("prog.ll")),
        &opts,
    )
    .expect("webgpu emit-ir failed");

    let rep = std::fs::read_to_string(&rep_path).unwrap();
    let wgsl = std::fs::read_to_string(&wgsl_path).unwrap();
    assert!(rep.contains("\"target\":\"webgpu\""), "{rep}");
    assert!(rep.contains("\"kernel_language\":\"WebGPU WGSL\""), "{rep}");
    assert!(rep.contains("DotF32"), "expected fused DotF32 in report: {rep}");
    assert!(wgsl.contains("@compute @workgroup_size(256, 1, 1)"), "{wgsl}");
    assert!(wgsl.contains("var<storage, read>"), "{wgsl}");
    assert!(wgsl.contains("var<storage, read_write>"), "{wgsl}");
    assert!(wgsl.contains("workgroupBarrier()"), "{wgsl}");
    assert!(wgsl.contains("cinch_wgsl_"), "{wgsl}");

    // 2. Emit standalone Wasm + WebGPU ES module JS bridge via `--array-target=wasm-webgpu`
    //    AND emit freestanding `wasm32-unknown-unknown` LLVM IR.
    let mjs_path = dir.join("prog.webgpu.mjs");
    let wasm_ll_path = dir.join("prog_wasm32.ll");
    let mut wopts = cinch::driver::DriverOptions::default();
    wopts.target = Some("wasm32-unknown-unknown".to_string());
    wopts.array_target = Some("wasm-webgpu".to_string());
    wopts.array_kernels_out = Some(mjs_path.clone());
    cinch::driver::driver_opts(
        cinch::driver::Mode::EmitIr,
        &dir.join("Main.cinch"),
        Some(&wasm_ll_path),
        &wopts,
    )
    .expect("wasm32 + wasm-webgpu emit-ir failed");

    let wasm_ll = std::fs::read_to_string(&wasm_ll_path).unwrap();
    assert!(
        wasm_ll.contains("target triple = \"wasm32-unknown-unknown\""),
        "expected wasm32 target triple"
    );
    assert!(
        wasm_ll.contains("cinch_device_open"),
        "expected cinch_device_open call in wasm32 IR"
    );

    let mjs = std::fs::read_to_string(&mjs_path).unwrap();
    assert!(mjs.contains(common::cinch_corpus::source("data_parallel_arrays", "webgpu_wasm_backend_wgsl_codegen_diagnostics_and_bridge_2")), "{mjs}");
    assert!(mjs.contains(common::cinch_corpus::source("data_parallel_arrays", "webgpu_wasm_backend_wgsl_codegen_diagnostics_and_bridge_3")), "{mjs}");
    assert!(mjs.contains(common::cinch_corpus::source("data_parallel_arrays", "webgpu_wasm_backend_wgsl_codegen_diagnostics_and_bridge_4")), "{mjs}");
    assert!(mjs.contains("navigator?.gpu"), "{mjs}");
    assert!(mjs.contains("cinch_webgpu_dot_f32"), "{mjs}");
    assert!(mjs.contains("cinch_webgpu_stencil_hist_u8"), "{mjs}");
    assert!(mjs.contains("fn dot_f32_relaxed"), "{mjs}");
    assert!(mjs.contains("fn stencil2d_u8_step"), "{mjs}");
    assert!(mjs.contains("cinch_wgsl_"), "{mjs}");

    // If `node` is installed, verify JS syntax and execute a mock GPUDevice smoke test!
    if let Ok(check) = std::process::Command::new("node")
        .arg("--check")
        .arg(&mjs_path)
        .output()
    {
        assert!(
            check.status.success(),
            "node --check failed on emitted .webgpu.mjs:\n{}",
            String::from_utf8_lossy(&check.stderr)
        );
        let smoke = dir.join("smoke_webgpu.mjs");
        let smoke_src = format!(
            r#"import {{ CinchWebGpuHost, createCinchWebGpuImports, CINCH_WGSL_SOURCE }} from {:?};
if (!CINCH_WGSL_SOURCE.includes("fn dot_f32_relaxed")) throw new Error("missing WGSL");
const dispatches = [];
const mockDevice = {{
  createShaderModule: ({{ code }}) => ({{ code }}),
  createComputePipeline: ({{ compute }}) => ({{
    entryPoint: compute.entryPoint,
    getBindGroupLayout: () => ({{}}),
  }}),
  createBindGroup: (desc) => desc,
  createBuffer: ({{ size, usage }}) => ({{
    size, usage, data: new Uint8Array(size), destroyed: false,
    destroy() {{ this.destroyed = true; }},
    async mapAsync() {{}},
    getMappedRange() {{ return this.data.buffer; }},
    unmap() {{}},
  }}),
  createCommandEncoder: () => ({{
    clearBuffer() {{}},
    copyBufferToBuffer(src, so, dst, d_o, len) {{
      dst.data.set(src.data.subarray(so, so + len), d_o);
    }},
    beginComputePass: () => ({{
      _pipe: null,
      setPipeline(p) {{ this._pipe = p; }},
      setBindGroup() {{}},
      dispatchWorkgroups(x, y, z) {{ dispatches.push([this._pipe.entryPoint, x, y, z]); }},
      end() {{}},
    }}),
    finish: () => ({{}}),
  }}),
  queue: {{
    writeBuffer(buf, off, src) {{
      const bytes = src instanceof Uint8Array ? src : new Uint8Array(src.buffer, src.byteOffset, src.byteLength);
      buf.data.set(bytes, off);
    }},
    submit() {{}},
  }},
}};
const host = new CinchWebGpuHost(mockDevice, {{ description: "mock-webgpu" }});
const b0 = host.uploadBytes(new Uint8Array(new Float32Array([1, 2, 3, 4]).buffer));
const r0 = host.rowReduceF32(b0, 2, 2);
const s0 = host.stencilHistogramU8(b0, 1, 4, 4, new Int32Array([0,0,0,0,1,0,0,0,0]), 1, 0, 2, 256);
const mem = new WebAssembly.Memory({{ initial: 1 }});
const imps = createCinchWebGpuImports(host, () => mem, {{ jspi: false }});
if (imps.cinch_webgpu.cinch_webgpu_available() !== 1) throw new Error("available != 1");
if (imps.cinch_webgpu.cinch_webgpu_open() !== 1) throw new Error("open != 1");
host.freeBuffer(b0);
host.freeBuffer(r0);
host.freeBuffer(s0);
if (dispatches.length < 4) throw new Error("expected >= 4 dispatches, got " + dispatches.length);
if (dispatches[0][0] !== "row_reduce_f32_inner") throw new Error("unexpected dispatch[0]: " + dispatches[0][0]);
if (dispatches[1][0] !== "stencil2d_u8_step") throw new Error("unexpected dispatch[1]: " + dispatches[1][0]);
if (dispatches[3][0] !== "hist_u8_many_small_frames") throw new Error("unexpected dispatch[3]: " + dispatches[3][0]);
"#,
            mjs_path.to_string_lossy()
        );
        std::fs::write(&smoke, smoke_src).unwrap();
        let run = std::process::Command::new("node")
            .arg(&smoke)
            .output()
            .expect("node smoke failed to spawn");
        assert!(
            run.status.success(),
            "WebGPU JS host bridge smoke test failed:\nstdout: {}\nstderr: {}",
            String::from_utf8_lossy(&run.stdout),
            String::from_utf8_lossy(&run.stderr)
        );
    }
    common::cleanup(&dir);

    // 3. `webgpu-required` / `wasm-webgpu-required` MUST reject F64 arrays (core WGSL lacks f64)
    let f64_src = common::cinch_corpus::source("data_parallel_arrays", "dot_f32_relaxed");
    let mut f64_sources = SOURCES.to_vec();
    f64_sources.push(("Main.cinch", f64_src));
    let f64_dir = common::project("dp_webgpu_reject_f64", &f64_sources);
    for req_target in ["webgpu-required", "wasm-webgpu-required"] {
        let mut ropts = cinch::driver::DriverOptions::default();
        ropts.array_target = Some(req_target.to_string());
        let err = cinch::driver::driver_opts(
            cinch::driver::Mode::EmitIr,
            &f64_dir.join("Main.cinch"),
            Some(&f64_dir.join("bad_f64.ll")),
            &ropts,
        )
        .expect_err(&format!("{req_target} should reject F64 array ops"));
        let msg = format!("{err}");
        assert!(
            msg.contains("WebGPU WGSL") && msg.contains("F64") && msg.contains("representation"),
            "{req_target} unexpected error: {msg}"
        );
    }
    common::cleanup(&f64_dir);

    // 4. `webgpu-required` MUST also reject sequential `array-foldl-f32`
    let fold_src = common::cinch_corpus::source("data_parallel_arrays", "dot_f32_relaxed_2");
    let mut fold_sources = SOURCES.to_vec();
    fold_sources.push(("Main.cinch", fold_src));
    let fold_dir = common::project("dp_webgpu_reject_fold", &fold_sources);
    let mut fopts = cinch::driver::DriverOptions::default();
    fopts.array_target = Some("webgpu-required".to_string());
    let err = cinch::driver::driver_opts(
        cinch::driver::Mode::EmitIr,
        &fold_dir.join("Main.cinch"),
        Some(&fold_dir.join("bad_fold.ll")),
        &fopts,
    )
    .expect_err("webgpu-required should reject array-foldl-f32");
    let msg = format!("{err}");
    assert!(
        msg.contains("WebGPU WGSL") && msg.contains("ordered sequential fold"),
        "webgpu-required fold unexpected error: {msg}"
    );
    common::cleanup(&fold_dir);
}

import io
import json
import os
from pathlib import Path
import sys
import tarfile
import tempfile
import unittest
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import bootstrap
import bootstrap_objects


class BootstrapContract(unittest.TestCase):
    def test_failed_smoke_prints_diagnostics_before_the_build_tree_disappears(self):
        with tempfile.TemporaryDirectory() as temp, patch.object(bootstrap, "BUILD", Path(temp)):
            def fail(command, directory, log):
                log.write_text("compiler failed\n")
                (directory / "program.ll.diagnostics").write_text("package read: unexpected EOF\n")
                (directory / "report.txt").write_text("frontend exit 7\n")
                return 7
            with patch.object(bootstrap, "run", side_effect=fail):
                with self.assertRaises(bootstrap.BootstrapError) as failure:
                    bootstrap.smoke(1, Path("cinch"))
            self.assertIn("exit 7", str(failure.exception))
            self.assertIn("unexpected EOF", str(failure.exception))
            self.assertIn("frontend exit 7", str(failure.exception))

    def test_failure_evidence_is_bounded_and_tolerates_absent_files(self):
        with tempfile.TemporaryDirectory() as temp:
            log = Path(temp) / "build.log"
            log.write_text("discarded line\n" * 100 + "important error\n" + "x" * 10000)
            evidence = bootstrap.failure_evidence(log, Path(temp) / "missing")
            self.assertIn("important error", evidence)
            self.assertEqual(len(evidence.splitlines()), 81)
            self.assertLessEqual(max(map(len, evidence.splitlines())), 2000)

    def test_seed_pgo_packs_the_training_contracts(self):
        from bootstrap_interfaces import canonical, interface_hash
        from pack_interfaces import PackedInterfaces

        fixture = Path(__file__).parent / "fixtures/checked-interface.json"
        document = bootstrap.read_json(fixture)
        with tempfile.TemporaryDirectory() as temp:
            stage = Path(temp)
            output = stage / "sources" / "build"
            output.mkdir(parents=True)
            (output / "training.cinchif").write_bytes(fixture.read_bytes())
            excluded = {**document, "module": "InWorkload"}
            (output / "excluded.cinchif").write_text(canonical(excluded))

            package = bootstrap.pgo_base_interfaces(stage, {"InWorkload"})

            self.assertEqual(package, stage / "pgo" / "interfaces.cpk")
            self.assertEqual(PackedInterfaces(package.read_bytes()).documents,
                             [(document["module"], interface_hash(document), document)])
            self.assertEqual(list(package.parent.iterdir()), [package])

    def test_seed_frontend_exits_before_the_checked_host_link(self):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            sources = root / "sources"
            (sources / "build").mkdir(parents=True)
            runtime = root / "target" / "release" / "libcinchruntime.a"
            runtime.parent.mkdir(parents=True)
            runner, compiler, log = root / "seed", root / "cinch", root / "build.log"
            manifest = sources / "build" / "Main.manifest.json"
            env = {"CINCH_CLANG": "shard-clang"}

            def emit(command, *args, **kwargs):
                if command[0] == runner:
                    bootstrap.write_json(manifest, {"link": {"words": ["-lchecked"],
                                                             "native_objects": [], "shared": False}})
                return 0

            with patch.object(bootstrap, "run", side_effect=emit) as run:
                code = bootstrap.compile_seed_stage(runner, sources, compiler, runtime, log, [], env)
            self.assertEqual(code, 0)
            frontend, link = run.call_args_list
            self.assertEqual(frontend.args[0], [runner, "emit-ir", sources / "Main.cinch", "-o", compiler.with_suffix(".ll")])
            self.assertEqual(link.args[0][:7], ["shard-clang", compiler.with_suffix(".ll"), "-O2", runtime,
                                                  "-o", compiler, "-lchecked"])
            self.assertEqual(link.kwargs["env_extra"], env)
            self.assertTrue(link.kwargs["append"])

            with patch.object(bootstrap, "run", return_value=4) as failed:
                self.assertEqual(bootstrap.compile_seed_stage(runner, sources, compiler, runtime, log, [], env), 4)
                failed.assert_called_once()
            with patch.object(bootstrap, "run", return_value=0) as custom:
                bootstrap.compile_seed_stage(runner, sources, compiler, runtime, log, ["--no-stack-alloc"], env)
                self.assertEqual(custom.call_args.args[0][1], "build")
                self.assertIn("--no-stack-alloc", custom.call_args.args[0])

    def test_identical_stage_ir_reuses_only_intact_shard_text(self):
        import shard_ir

        with tempfile.TemporaryDirectory() as temp, patch.object(bootstrap, "BUILD", Path(temp)):
            first, second = Path(temp) / "stage2", Path(temp) / "stage3"
            first.mkdir()
            second.mkdir()
            ir = "define i32 @foo() {\n  ret i32 1\n}\n"
            for stage in [first, second]:
                (stage / "compiler.ll").write_text(ir)
            with patch.object(shard_ir, "write_shards", wraps=shard_ir.write_shards) as split:
                _, paths = bootstrap.prepare_link_ir(first / "compiler.ll", 2)
                expected = [path.read_bytes() for path in paths]
                self.assertEqual(bootstrap.prepare_link_ir(second / "compiler.ll", 2)[1], paths)
                split.assert_called_once()
                paths[0].write_bytes(b"changed")
                bootstrap.prepare_link_ir(second / "compiler.ll", 2)
                self.assertEqual([path.read_bytes() for path in paths], expected)
                (second / "compiler.ll").write_text(ir.replace("ret i32 1", "ret i32 2"))
                _, changed = bootstrap.prepare_link_ir(second / "compiler.ll", 2)
                self.assertNotEqual([path.read_bytes() for path in changed], expected)
                self.assertEqual(split.call_count, 3)

    def test_compiler_snapshot_excludes_neighboring_reproduction_clients(self):
        """A retained Main client beside the compiler cannot alter its source closure or aliases."""
        original = bootstrap.ROOT
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            (root / "compiler").mkdir()
            (root / "compiler" / "pins").mkdir()
            for path in (original / "compiler").glob("Cinch.*.cinch"):
                (root / "compiler" / path.name).write_bytes(path.read_bytes())
            (root / "compiler/programs").symlink_to(original / "compiler/programs", target_is_directory=True)
            (root / "seed").symlink_to(original / "seed", target_is_directory=True)
            (root / "compiler/pins/library-provider.lock.json").write_bytes((original / "compiler/pins/library-provider.lock.json").read_bytes())
            with patch.object(bootstrap, "ROOT", root):
                before = bootstrap.collect_compiler_sources()
                (root / "compiler/regression-client.cinch").write_text("module Main where\n  main :: Int\n  main = 0\n")
                after = bootstrap.collect_compiler_sources()
            self.assertEqual(before, after)
            self.assertNotIn("regression-client", after["Main.cinch"].decode())

    def test_seed_runtime_failure_cannot_fall_back_to_a_debug_archive(self):
        with tempfile.TemporaryDirectory() as temp:
            build = Path(temp)
            files = {"seed/runtime/src/lib.rs": b"pinned runtime"}
            lock = {"revision": "seed", "source_sha256": bootstrap.source_hash(files)}
            archive = build / "seed-sources" / bootstrap.digest(json.dumps(lock, sort_keys=True).encode())
            runtime = archive / "seed/runtime"
            (runtime / "src").mkdir(parents=True)
            (runtime / "src/lib.rs").write_bytes(files["seed/runtime/src/lib.rs"])
            (runtime / "Cargo.toml").write_text("pinned package")
            debug = runtime / "target/debug/libcinchruntime.a"
            debug.parent.mkdir(parents=True)
            debug.write_bytes(b"working debug runtime")
            with patch.object(bootstrap, "BUILD", build), \
                    patch.object(bootstrap, "seed_inputs", return_value=(lock, b"")), \
                    patch.object(bootstrap, "seed_sources", return_value=files), \
                    patch.object(bootstrap, "run", return_value=1):
                with self.assertRaisesRegex(bootstrap.BootstrapError, "optimized seed runtime did not build"):
                    bootstrap.build_seed_runtime()
            self.assertEqual(debug.read_bytes(), b"working debug runtime")

    def test_stage1_cache_is_invalidated_when_its_seed_runtime_changes(self):
        with tempfile.TemporaryDirectory() as temp:
            build = Path(temp)
            stage = build / "stage1"
            (stage / "sources/build").mkdir(parents=True)
            files = {"Main.cinch": b"frozen compiler source"}
            builder = build / "seed"
            builder.write_bytes(b"same seed compiler")
            runtime = build / "runtime.a"
            runtime.write_bytes(b"optimized runtime A")
            inputs = {"protocol": bootstrap.PROTOCOL, "host": bootstrap.HOST,
                      "source_sha256": bootstrap.source_hash(files),
                      "builder_sha256": bootstrap.file_hash(builder), "built_by_stage": 0,
                      "shard_count": bootstrap.JOBS,
                      "seed_flags": bootstrap.seed_flags(),
                      "seed_runtime_profile": "release", "seed_runtime_sha256": bootstrap.file_hash(runtime)}
            (stage / "compiler.cinch").write_bytes(bootstrap.bundle(files))
            (stage / "sources/build/Main.manifest.json").write_text("{}")
            compiler = stage / "cinch"
            compiler.write_bytes(b"previous compiler")
            compiler.chmod(0o755)
            seed_ir = compiler.with_suffix(".ll")
            seed_ir.write_bytes(b"old linker input")
            log = stage / "build.log"
            log.write_text("")
            bootstrap.record_build(stage, inputs, 0, log)

            def fail_seed_build(command, cwd, log, **kwargs):
                seed_ir.write_bytes(b"failed linker input")
                return 9

            with patch.object(bootstrap, "BUILD", build), \
                    patch.object(bootstrap, "build_seed", return_value=builder), \
                    patch.object(bootstrap, "compiler_sources", return_value=files), \
                    patch.object(bootstrap, "build_seed_runtime", return_value=runtime), \
                    patch.object(bootstrap, "run", side_effect=fail_seed_build) as invoke:
                self.assertEqual(bootstrap.build_stage(1), compiler)
                invoke.assert_not_called()
                self.assertFalse(seed_ir.exists())
                runtime.write_bytes(b"optimized runtime B")
                with self.assertRaises(bootstrap.BootstrapError):
                    bootstrap.build_stage(1)
                self.assertEqual(invoke.call_count, 1)
                self.assertFalse(compiler.exists(), "a failed runtime-triggered rebuild left a stale compiler")
                self.assertEqual(seed_ir.read_bytes(), b"failed linker input")

    def test_stage1_releases_seed_ir_after_a_verified_link(self):
        with tempfile.TemporaryDirectory() as temp:
            build = Path(temp)
            builder, runtime, files = self.stage_fixture(build)
            archive = build / "target/release/libcinchruntime.a"
            archive.parent.mkdir(parents=True)
            runtime.rename(archive)
            runtime = archive
            compiler = build / "stage1/cinch"
            seed_ir = compiler.with_suffix(".ll")

            def seed_build(command, cwd, log, **kwargs):
                if command[0] == builder:
                    seed_ir.write_bytes(b"linker input")
                    bootstrap.write_json(cwd / "build/Main.manifest.json",
                                         {"link": {"words": [], "native_objects": [], "shared": False}})
                else:
                    self.assertTrue(seed_ir.is_file())
                    compiler.write_bytes(b"linked compiler")
                    compiler.chmod(0o755)
                log.write_text("")
                return 0

            with patch.object(bootstrap, "BUILD", build), \
                    patch.object(bootstrap, "build_seed", return_value=builder), \
                    patch.object(bootstrap, "compiler_sources", return_value=files), \
                    patch.object(bootstrap, "build_seed_runtime", return_value=runtime), \
                    patch.object(bootstrap, "run", side_effect=seed_build):
                self.assertEqual(bootstrap.build_stage(1), compiler)
            self.assertFalse(seed_ir.exists())
            self.assertTrue(bootstrap.cached(compiler.parent, bootstrap.read_json(compiler.parent / "stage.json")["inputs"]))

    def test_seed_stage_imports_every_bundled_compiler_module(self):
        files = bootstrap.collect_compiler_sources()
        entry = files["Main.cinch"].decode()
        modules = sorted(name[:-6] for name in files if name.endswith(".cinch") and name != "Main.cinch")
        for index, module in enumerate(modules):
            self.assertEqual(entry.count(f"  import {module} as CompilerSource{index}\n"), 1)
        original = (bootstrap.ROOT / "compiler/programs/Run.Pipeline.cinch").read_text()
        without_imports = "".join(line for line in entry.splitlines(keepends=True)
                                  if not line.startswith("  import ") or " as CompilerSource" not in line)
        self.assertEqual(without_imports, original)

    def test_the_compiler_source_set_carries_the_parmap_prelude_module(self):
        # `parMap` lowers through `Data.Array`'s `array-from-list` and
        # `array-to-list` (`Cinch.Infer.par-map-array-call`), and that
        # module is not in the embedded base package, so a `parMap` anywhere
        # in the compiler resolves only when the module is in the same source
        # set. The bundle has to carry the module's real bytes, because the
        # fixed point publishes its interface and the seed checks the closure.
        files = bootstrap.collect_compiler_sources()
        self.assertIn("Data.Array", bootstrap.COMPILER_PRELUDE)
        source = bootstrap.ROOT / "seed/prelude/Data/Array.cinch"
        self.assertEqual(files["Data.Array.cinch"], source.read_bytes())
        self.assertEqual(files["Data.Array.cinch"].count(b"module Data.Array where"), 1)
        # It is imported like every other bundled module, under a qualified
        # alias, so its exports stay out of the entry's own scope.
        entry = files["Main.cinch"].decode()
        modules = sorted(name[:-6] for name in files if name.endswith(".cinch") and name != "Main.cinch")
        self.assertIn("Data.Array", modules)
        self.assertEqual(entry.count(f"  import Data.Array as CompilerSource{modules.index('Data.Array')}\n"), 1)
        # The base package must not also provide it: a module that is both
        # embedded and a source would be a duplicate definition, and the
        # whole point of the entry is that the base package lacks it.
        package = json.loads((bootstrap.ROOT / "seed/prelude/cinch-base.cinchpkg").read_text())
        self.assertNotIn("Data.Array", [module["name"] for module in package["modules"]])

    def test_fixed_point_requires_matching_executables(self):
        with tempfile.TemporaryDirectory() as temp:
            build = Path(temp)
            for stage in ("stage2", "stage3"):
                directory = build / stage
                directory.mkdir()
                (directory / "cinch").write_bytes(stage.encode())
                (directory / "compiler.ll").write_bytes(b"identical IR")
                (directory / "compiler.ll.cpk").write_bytes(b"identical interface package")
            with patch.object(bootstrap, "BUILD", build), \
                    patch.object(bootstrap, "build_seed", return_value=build / "stage0/cinch") as seed, \
                    patch.object(bootstrap, "build_next_stage", side_effect=lambda n, previous: build / f"stage{n}/cinch") as step, \
                    patch.object(bootstrap, "smoke") as smoke, \
                    patch.object(bootstrap, "compiler_sources", return_value={}), \
                    patch.object(bootstrap, "require_compiler_interfaces"), \
                    patch.object(bootstrap, "check_interface_consumer") as consumer, \
                    patch.object(bootstrap, "check_changed_source") as changed:
                with self.assertRaisesRegex(bootstrap.BootstrapError, "compiler executables differ"):
                    bootstrap.check_fixed_point()
                consumer.assert_not_called()
                changed.assert_not_called()
                seed.reset_mock()
                step.reset_mock()
                smoke.reset_mock()
                (build / "stage3/cinch").write_bytes(b"stage2")
                bootstrap.check_fixed_point()
                consumer.assert_called_once()
                changed.assert_called_once()
                seed.assert_called_once_with()
                self.assertEqual([args.args for args in smoke.call_args_list],
                                 [(n, build / f"stage{n}/cinch") for n in range(4)])
                self.assertEqual([args.args for args in step.call_args_list],
                                 [(n, build / f"stage{n - 1}/cinch") for n in (1, 2, 3)])

    def test_base_interfaces_cannot_stand_in_for_compiler_fixed_point_contracts(self):
        from bootstrap_interfaces import interface_hash
        from pack_interfaces import pack

        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            module_names = ("Main", "Cinch.Check")
            files = {name + ".cinch": b"source" for name in module_names}
            template = bootstrap.read_json(Path(__file__).parent / "fixtures/checked-interface.json")
            runtime_abi = bootstrap.library_provider_lock()["runtime_abi"]

            def contract(name, abi=runtime_abi):
                doc = {**template, "module": name, "runtime_abi": abi}
                return name, interface_hash(doc), doc

            base = root / "base.cpk"
            produced = root / "compiler.ll.cpk"
            base.write_bytes(pack([contract("Data.Core")]))
            with self.assertRaisesRegex(bootstrap.BootstrapError, "missing actual compiler interface package"):
                bootstrap.require_compiler_interfaces(root, files)
            produced.write_bytes(pack([contract("Main")]))
            with self.assertRaisesRegex(bootstrap.BootstrapError, "compiler interface modules differ"):
                bootstrap.require_compiler_interfaces(root, files)
            produced.write_bytes(pack([contract(name) for name in module_names]))
            bootstrap.require_compiler_interfaces(root, files)
            wrong_abi = 5 if runtime_abi == 6 else 6
            produced.write_bytes(pack([contract("Main", wrong_abi), contract("Cinch.Check")]))
            with self.assertRaisesRegex(bootstrap.BootstrapError, "wrong runtime ABI"):
                bootstrap.require_compiler_interfaces(root, files)
            name, _, doc = contract("Main")
            produced.write_bytes(pack([(name, "incorrect", doc), contract("Cinch.Check")]))
            with self.assertRaisesRegex(bootstrap.BootstrapError, "invalid packed interface identity"):
                bootstrap.require_compiler_interfaces(root, files)

    def test_packed_base_excludes_compiler_implementation_dependencies(self):
        base = {"module": "Data.Core", "imports": []}
        row = {"module": "Data.Core", "iface_hash": "checked-base-hash", "interface": base}
        metadata = {"interfaces": [row]}
        package = {"modules": [{"name": "Data.Core"}]}
        identities = bootstrap_objects.admitted_interface_identities(bootstrap, metadata, package)
        self.assertEqual(identities, [("Data.Core", "checked-base-hash")])
        row["interface"] = {**base, "imports": [{"module": "Cinch.Check"}]}
        with self.assertRaisesRegex(bootstrap.BootstrapError, "depends on compiler implementation"):
            bootstrap_objects.admitted_interface_identities(bootstrap, metadata, package)

    def test_runtime_abi_preparation_is_exact_and_part_of_source_identity(self):
        live = (bootstrap.ROOT / "compiler/Cinch.RuntimeAbi.cinch").read_bytes()
        self.assertEqual(live, bootstrap.runtime_abi_source(10))
        pinned = bootstrap.collect_compiler_sources()
        lock = bootstrap.library_provider_lock()
        self.assertEqual(pinned["Cinch.RuntimeAbi.cinch"], bootstrap.runtime_abi_source(lock["runtime_abi"]))
        prepared = {}
        for runtime_abi in bootstrap.RUNTIME_ABIS:
            with self.subTest(runtime_abi=runtime_abi), patch.object(bootstrap, "library_provider_lock", return_value={**lock, "runtime_abi": runtime_abi}):
                prepared[runtime_abi] = bootstrap.collect_compiler_sources()
            self.assertEqual(prepared[runtime_abi]["Cinch.RuntimeAbi.cinch"], bootstrap.runtime_abi_source(runtime_abi))
            self.assertIn(f"runtime-abi = {runtime_abi}".encode(), bootstrap.bundle(prepared[runtime_abi]))
            self.assertIn(f"runtime-abi-int = {runtime_abi}".encode(), prepared[runtime_abi]["Cinch.RuntimeAbi.cinch"])
        self.assertEqual(len({bootstrap.source_hash(files) for files in prepared.values()}), len(bootstrap.RUNTIME_ABIS))
        for invalid in (None, True, "5", 0, 4, 99):
            with self.assertRaises(bootstrap.BootstrapError):
                bootstrap.runtime_abi_source(invalid)
        with patch.object(bootstrap, "library_provider_lock", return_value={"runtime_abi": 99}):
            with self.assertRaises(bootstrap.BootstrapError):
                bootstrap.collect_compiler_sources()

    def test_stage_commands_keep_build_and_test_workers_serial(self):
        with patch.dict(os.environ, {"CARGO_BUILD_JOBS": "32", "RUST_TEST_THREADS": "32"}, clear=True):
            env = bootstrap.environment()
            self.assertEqual(env["CARGO_BUILD_JOBS"], "1")
            self.assertEqual(env["RUST_TEST_THREADS"], "1")
            for profile in ("DEV", "TEST", "RELEASE"):
                self.assertEqual(env[f"CARGO_PROFILE_{profile}_CODEGEN_UNITS"], "1")

    def test_source_identity_includes_names_and_bytes(self):
        first = {"B.cinch": b"b", "A.cinch": b"a"}
        self.assertEqual(bootstrap.source_hash(first), bootstrap.source_hash(dict(reversed(list(first.items())))))
        self.assertNotEqual(bootstrap.source_hash(first), bootstrap.source_hash({**first, "A.cinch": b"changed"}))
        self.assertNotEqual(bootstrap.source_hash(first), bootstrap.source_hash({"C.cinch": b"b", "A.cinch": b"a"}))
        self.assertEqual(bootstrap.bundle(first), bootstrap.bundle(dict(reversed(list(first.items())))))

    def test_heap_caps_are_preserved_and_never_disabled_or_raised(self):
        for value in ("1M", "2G", "2147483648", "0001k"):
            with patch.dict(os.environ, {"CINCH_HEAP_LIMIT": value}, clear=True):
                self.assertEqual(bootstrap.environment()["CINCH_HEAP_LIMIT"], value)
        for value in ("0", "3G", "2147483649", "bad", ""):
            with patch.dict(os.environ, {"CINCH_HEAP_LIMIT": value}, clear=True):
                with self.assertRaises(bootstrap.BootstrapError):
                    bootstrap.environment()

    def test_exit_zero_without_compiler_is_not_a_successful_stage(self):
        with tempfile.TemporaryDirectory() as temp:
            directory = Path(temp)
            log = directory / "build.log"
            log.write_text("")
            with self.assertRaises(bootstrap.BootstrapError):
                bootstrap.record_build(directory, {"built_by_stage": 1}, 0, log)
            self.assertEqual(bootstrap.read_json(directory / "stage.json")["status"], "failed")

    def test_self_build_requires_ir_and_report_as_well_as_executable(self):
        with tempfile.TemporaryDirectory() as temp:
            directory = Path(temp)
            exe = directory / "cinch"
            exe.write_bytes(b"compiler")
            exe.chmod(0o755)
            log = directory / "build.log"
            log.write_text("")
            with self.assertRaises(bootstrap.BootstrapError):
                bootstrap.record_build(directory, {"built_by_stage": 1}, 0, log)

    def test_cache_rechecks_outputs_and_inputs(self):
        with tempfile.TemporaryDirectory() as temp:
            directory = Path(temp)
            exe = directory / "cinch"
            exe.write_bytes(b"compiler")
            exe.chmod(0o755)
            (directory / "compiler.ll").write_text("IR")
            (directory / "base.cpk").write_bytes(b"packed interfaces")
            (directory / "base-objects.json").write_text("{}")
            (directory / "link-report.txt").write_text("clang-exit: 0\nartifact-exit: 1\n")
            log = directory / "build.log"
            log.write_text("")
            inputs = {"built_by_stage": 1, "source_sha256": "original"}
            bootstrap.record_build(directory, inputs, 0, log)
            self.assertTrue(bootstrap.cached(directory, inputs))
            self.assertFalse(bootstrap.cached(directory, {**inputs, "source_sha256": "changed"}))
            record = bootstrap.read_json(directory / "stage.json")
            del record["artifacts"]["compiler.ll"]
            bootstrap.write_json(directory / "stage.json", record)
            self.assertFalse(bootstrap.cached(directory, inputs), "a truncated manifest cannot waive required artifacts")
            bootstrap.record_build(directory, inputs, 0, log)
            (directory / "compiler.ll").write_text("corrupt")
            self.assertFalse(bootstrap.cached(directory, inputs))

    def test_seed_built_compiler_also_requires_its_frozen_source_bundle(self):
        with tempfile.TemporaryDirectory() as temp:
            directory = Path(temp)
            exe = directory / "cinch"
            exe.write_bytes(b"compiler")
            exe.chmod(0o755)
            log = directory / "build.log"
            log.write_text("")
            with self.assertRaises(bootstrap.BootstrapError):
                bootstrap.record_build(directory, {"built_by_stage": 0, "source_sha256": "compiler"}, 0, log)

    def test_successful_link_with_a_broken_compiler_entry_is_not_built(self):
        with tempfile.TemporaryDirectory() as temp:
            directory = Path(temp)
            exe = directory / "cinch"
            exe.write_bytes(b"compiler")
            exe.chmod(0o755)
            (directory / "compiler.ll").write_text("IR")
            (directory / "base.cpk").write_bytes(b"packed interfaces")
            (directory / "base-objects.json").write_text("{}")
            (directory / "link-report.txt").write_text("clang-exit: 0\nartifact-exit: 73\n")
            log = directory / "build.log"
            log.write_text("")
            with self.assertRaises(bootstrap.BootstrapError):
                bootstrap.record_build(directory, {"built_by_stage": 1}, 0, log)

    def stage_fixture(self, directory):
        builder = directory / "selected-cinch"
        builder.write_bytes(b"Cinch frontend identity")
        runtime = directory / "libcinchruntime.a"
        runtime.write_bytes(b"pinned runtime identity")
        return builder, runtime, {"Main.cinch": b"source supplied only to Cinch"}

    def provider_fixture(self, runtime):
        library = runtime.parent / "library.o"
        from pack_interfaces import pack

        metadata = runtime.parent / "library.cpk"
        if not library.exists():
            library.write_bytes(b"verified library-only object")
            metadata.write_bytes(pack([], {"interfaces": []}))
        return {"runtime": runtime, "object": library,
                "interfaces": {"schema": 1, "interfaces": []},
                "configuration": {"schema": 1, "target": "test-host", "object": str(library),
                                  "metadata": str(metadata), "object_sha256": bootstrap.file_hash(library),
                                  "metadata_sha256": bootstrap.file_hash(metadata)},
                "interface_package": metadata,
                "identity": {"producer_sha256": "verified library producer", "runtime_abi": 5,
                             "artifacts": {"library.cpk": bootstrap.file_hash(metadata)}}}

    def test_typed_self_build_uses_only_cinch_then_links_and_checks_the_compiler_entry(self):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            builder, runtime, files = self.stage_fixture(root)
            directory = root / "stage2"
            calls = []

            def command(args, cwd, log, *, append=False):
                calls.append([str(arg) for arg in args])
                log.write_text("observed selected command")
                if args[0] == builder:
                    self.assertEqual(args[1:3], ["--emit-ir-with-interfaces", "--interfaces"])
                    self.assertEqual(len(args), 8)
                    self.assertEqual(args[3], directory / "base.cpk")
                    self.assertTrue(args[3].read_bytes().startswith(b"CINCHPK4"))
                    self.assertEqual(args[4:6], ["--objects", directory / "base-objects.json"])
                    compact = bootstrap.read_json(args[5])
                    self.assertEqual(compact["metadata"], str(args[3].resolve()))
                    self.assertEqual(compact["metadata_sha256"], bootstrap.file_hash(args[3]))
                    Path(args[-1]).write_text("typed IR")
                    (directory / "compiler.ll.cpk").write_bytes(b"checked interface package")
                    return 0
                if str(args[0]) == "selected-clang":
                    self.assertTrue(append)
                    self.assertEqual(args[1:3], ["-O2", "-Wno-override-module"])
                    # Every stage compiles its module from one content
                    # addressed path, never from the stage directory.
                    self.assertEqual(args[3].name, "compiler.ll")
                    self.assertIn("shards", args[3].parts)
                    self.assertEqual(args[3].read_text(), "typed IR")
                    self.assertEqual(args[4:6], [runtime.parent / "library.o", runtime])
                    exe = directory / "cinch"
                    exe.write_bytes(b"linked compiler")
                    exe.chmod(0o755)
                    return 0
                self.assertEqual(args, [directory / "cinch"])
                self.assertTrue(append)
                return 1

            with patch.object(bootstrap, "runtime_provider", side_effect=lambda: self.provider_fixture(runtime)), \
                    patch.object(bootstrap, "BUILD", root), \
                    patch.dict(os.environ, {"CINCH_CLANG": "selected-clang"}), \
                    patch.object(bootstrap, "run", side_effect=command):
                bootstrap.build_self(builder, files, directory, 1)
                self.assertEqual(len(calls), 3)
                self.assertEqual((directory / "link-report.txt").read_text(), "clang-exit: 0\nartifact-exit: 1\n")
                inputs = bootstrap.read_json(directory / "stage.json")["inputs"]
                self.assertEqual(inputs["frontend_mode"], "typed-ir-packed-objects")
                self.assertEqual(inputs["interface_output"], "checked-package")
                self.assertEqual(inputs["runtime_archive_sha256"], bootstrap.file_hash(runtime))
                self.assertEqual(inputs["interface_package_sha256"], bootstrap.file_hash(directory / "base.cpk"))
                self.assertFalse((directory / "base-interfaces.json").exists())
                self.assertFalse((directory / "objects.json").exists())
                bootstrap.build_self(builder, files, directory, 1)
                self.assertEqual(len(calls), 3, "identical frozen inputs should reuse the verified compiler")
                runtime.write_bytes(b"different runtime object")
                bootstrap.build_self(builder, files, directory, 1)
                self.assertEqual(len(calls), 6, "a changed runtime object must invalidate the cached compiler")
                (root / "library.o").write_bytes(b"different native library object")
                bootstrap.build_self(builder, files, directory, 1)
                self.assertEqual(len(calls), 9, "changed dependency code must invalidate the cached compiler")
                (directory / "base-objects.json").write_text("corrupted stage configuration")
                bootstrap.build_self(builder, files, directory, 1)
                self.assertEqual(len(calls), 12, "a changed admission configuration must invalidate the cache")
                (directory / "base.cpk").write_text("corrupted stage package")
                bootstrap.build_self(builder, files, directory, 1)
                self.assertEqual(len(calls), 15, "a changed interface package must invalidate the cache")

    def test_typed_refusal_never_calls_a_linker_or_falls_back_to_native(self):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            builder, runtime, files = self.stage_fixture(root)
            directory = root / "stage2"

            def refused(args, cwd, log, **kwargs):
                self.assertEqual(args[0], builder)
                self.assertEqual(args[1], "--emit-ir-with-interfaces")
                log.write_text("")
                (directory / "compiler.ll.diagnostics").write_text("bootstrap.runtime-ir:1:1: unavailable layout")
                return 5

            with patch.object(bootstrap, "runtime_provider", side_effect=lambda: self.provider_fixture(runtime)), \
                    patch.object(bootstrap, "run", side_effect=refused) as run:
                with self.assertRaisesRegex(bootstrap.BootstrapError, "unavailable layout"):
                    bootstrap.build_self(builder, files, directory, 1)
                self.assertEqual(run.call_count, 1)
                self.assertFalse((directory / "cinch").exists())
                self.assertFalse((directory / "link-report.txt").exists())

    def test_link_failure_is_visible_even_when_frontend_diagnostics_are_empty(self):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            builder, runtime, files = self.stage_fixture(root)
            directory = root / "stage2"

            def command(args, cwd, log, *, append=False):
                if args[0] == builder:
                    (directory / "compiler.ll").write_text("typed IR")
                    (directory / "compiler.ll.diagnostics").write_text("")
                    log.write_text("")
                    return 0
                log.write_text("linker rejected the runtime archive")
                return 19

            with patch.object(bootstrap, "runtime_provider", side_effect=lambda: self.provider_fixture(runtime)), \
                    patch.object(bootstrap, "BUILD", root), \
                    patch.object(bootstrap, "run", side_effect=command) as run:
                with self.assertRaisesRegex(bootstrap.BootstrapError, "linker rejected"):
                    bootstrap.build_self(builder, files, directory, 1)
                self.assertEqual(run.call_count, 2)
                self.assertEqual((directory / "link-report.txt").read_text(), "clang-exit: 19\n")

    def test_linker_success_without_a_runnable_compiler_is_a_failed_stage(self):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            builder, runtime, files = self.stage_fixture(root)
            directory = root / "stage2"

            def command(args, cwd, log, **kwargs):
                log.write_text("")
                if args[0] == builder:
                    (directory / "compiler.ll").write_text("typed IR")
                return 0

            with patch.object(bootstrap, "runtime_provider", side_effect=lambda: self.provider_fixture(runtime)), \
                    patch.object(bootstrap, "BUILD", root), \
                    patch.object(bootstrap, "run", side_effect=command) as run:
                with self.assertRaisesRegex(bootstrap.BootstrapError, "without a runnable compiler"):
                    bootstrap.build_self(builder, files, directory, 1)
                self.assertEqual(run.call_count, 2)

    def test_seed_archive_cannot_escape_snapshot_or_add_links(self):
        for name, kind in (("../escape", tarfile.REGTYPE), ("seed/link", tarfile.SYMTYPE)):
            archive = io.BytesIO()
            with tarfile.open(fileobj=archive, mode="w") as tar:
                item = tarfile.TarInfo(name)
                item.type = kind
                item.linkname = "/outside"
                tar.addfile(item)
            with tempfile.TemporaryDirectory() as temp:
                with self.assertRaises(bootstrap.BootstrapError):
                    bootstrap.extract_sources(archive.getvalue(), Path(temp))
                self.assertEqual(list(Path(temp).iterdir()), [])

    def test_unchanged_compiler_behavior_cannot_pass_the_changed_source_gate(self):
        with tempfile.TemporaryDirectory() as temp:
            directory = Path(temp)
            compiler = directory / "unchanged-compiler"
            compiler.write_text("#!/usr/bin/env python3\n"
                                "from pathlib import Path\nimport sys\n"
                                "Path(sys.argv[2] + '.diagnostics').write_text('bootstrap.check: type mismatch')\n"
                                "sys.exit(4)\n")
            compiler.chmod(0o755)
            product = directory / "changed-source" / "stage2"
            product.mkdir(parents=True)
            files = {"Cinch.Check.cinch": b'  rung = "bootstrap.check"\n'}
            with patch.object(bootstrap, "BUILD", directory), \
                    patch.object(bootstrap, "compiler_sources", return_value=files), \
                    patch.object(bootstrap, "build_self", return_value=compiler) as build:
                with self.assertRaisesRegex(bootstrap.BootstrapError, "changed diagnostic behavior"):
                    bootstrap.check_changed_source()
                self.assertEqual(build.call_args.args[0], directory / "stage2" / "cinch")
                self.assertEqual(build.call_args.args[3], 2)
                self.assertEqual(build.call_args.kwargs["opt_level"], 0)
                self.assertFalse(build.call_args.kwargs["publish_interfaces"])
            self.assertFalse((product / "probe" / "checked.json").exists())

    def test_nix_and_workflow_cover_all_compiler_prelude_sources(self):
        nix_text = (bootstrap.ROOT / "tooling/nix/default.nix").read_text()
        workflow_text = (bootstrap.ROOT / ".github/workflows/ladder-cache.yml").read_text()
        self.assertIn("compiler/Cinch.*.cinch", workflow_text)
        for name in sorted(bootstrap.collect_compiler_sources()):
            if name.startswith("Cinch.") or name == "Main.cinch" or not name.endswith(".cinch"):
                continue
            rel = f"seed/prelude/{name[:-6].replace('.', '/')}.cinch"
            self.assertTrue((bootstrap.ROOT / rel).is_file(), f"missing prelude file {rel}")
            self.assertIn(f'/{rel}"', nix_text, f"{rel} missing from tooling/nix/default.nix ladderSources")
            self.assertIn(f'"{rel}"', workflow_text, f"{rel} missing from .github/workflows/ladder-cache.yml paths")

    def test_prebuilt_compiler_distinguishes_patched_seed_from_provider_at_same_revision(self):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            rev = "a" * 40
            seed_sha = "1" * 64
            prov_sha = "2" * 64
            for sha in (seed_sha, prov_sha):
                exe = root / sha / "cinch"
                exe.parent.mkdir(parents=True)
                exe.write_text("#!/bin/sh\nexit 0\n")
                exe.chmod(0o755)
            with patch.dict(os.environ, {"CINCH_PREBUILT_COMPILERS": str(root)}):
                self.assertEqual(bootstrap.prebuilt_compiler(rev, seed_sha), root / seed_sha / "cinch")
                self.assertEqual(bootstrap.prebuilt_compiler(rev, prov_sha), root / prov_sha / "cinch")
            nix_text = (bootstrap.ROOT / "tooling/nix/default.nix").read_text()
            self.assertIn("${seedLock.source_sha256}/cinch", nix_text)
            self.assertIn("${providerLock.source_sha256}/cinch", nix_text)


if __name__ == "__main__":
    unittest.main()

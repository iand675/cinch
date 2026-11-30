from concurrent.futures import ThreadPoolExecutor
import json
import os
from pathlib import Path
import sys
import tempfile
import unittest
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import bootstrap
import bootstrap_objects
from pack_interfaces import pack


class LibraryProviderContract(unittest.TestCase):
    def test_demands_are_actual_concrete_vectors_and_defining_identities(self):
        function, factory, signature = "i.Data$2eList$2ereverse", "i.Data$2eList$2eFromList_List", "i.Library$2e$ce$a0"
        lines = [f"bootstrap.runtime-ir:1:2: checked external variant is absent from the runtime object: {function} [T]",
                 f"bootstrap.runtime-ir:1:3: checked external variant is absent from the runtime object: {function} [R]",
                 f"bootstrap.runtime-ir:1:4: checked factory variant is absent from the runtime object: {factory} [O]",
                 f"bootstrap.runtime-ir:2:1: method representation has no planned declaring-class slot: {signature}:3 [RT]",
                 f"bootstrap.check:1:2: checked external variant is absent from the runtime object: {function} [T]",
                 f"bootstrap.runtime-ir:1:2: checked external variant is absent from the runtime object: {function} [P]",
                "bootstrap.runtime-ir:1:2: checked external variant is absent from the runtime object: i.$ed$a0$80 [R]"]
        roots = bootstrap_objects.requested_roots("\n".join(lines + lines))
        self.assertEqual(roots, {"schema": 1,
                                "units": [{"symbol": "Data.List.reverse", "classes": "R"}, {"symbol": "Data.List.reverse", "classes": "T"}],
                                "dictionaries": [{"symbol": "Data.List.FromList_List", "classes": "O"}],
                                "methods": [{"class": "Library.Π", "slot": 3, "own": "RT"}]})

    def fixture(self, directory, source_tree="compiler"):
        root = directory / "checkout"
        (root / "compiler").mkdir(parents=True)
        lock = {"schema": 1, "runtime_abi": 10, "revision": "a" * 40, "source_sha256": "b" * 64}
        bootstrap.write_json(root / "compiler/pins/library-provider.lock.json", lock)
        (root / "compiler/Cinch.RuntimeAbi.cinch").write_bytes(bootstrap.runtime_abi_source(10))
        bootstrap.write_json(root / "compiler/pins/library-object-roots.json", {"schema": 1, "units": []})
        snapshot = directory / "pinned-source"
        (snapshot / source_tree / "prelude").mkdir(parents=True)
        bootstrap.write_json(snapshot / source_tree / "prelude/cinch-base.cinchpkg", {"modules": [{"name": "Data.Core"}]})
        return root, snapshot

    def test_only_generated_library_root_reaches_native_and_corrupt_inputs_rebuild(self):
        with tempfile.TemporaryDirectory() as temp:
            directory = Path(temp)
            root, snapshot = self.fixture(directory, source_tree="seed")
            calls = []

            def run(args, cwd, log, **kwargs):
                calls.append(args)
                log.write_text("observed producer command")
                if str(args[0]) == "cargo":
                    target = Path(args[args.index("--target-dir") + 1])
                    (target / "release").mkdir(parents=True, exist_ok=True)
                    if "--bin" in args:
                        binary = target / "release/cinch"
                        binary.write_bytes(b"#!/bin/sh\nprintf '%s\\n' --interface-package-private\n")
                        binary.chmod(0o755)
                    else:
                        (target / "release/libcinchruntime.a").write_bytes(b"matching runtime")
                else:
                    self.assertEqual(args[1], "emit-object")
                    self.assertEqual(Path(args[2]).read_bytes(), bootstrap_objects.ENTRY)
                    self.assertNotIn(b"Cinch.", Path(args[2]).read_bytes())
                    self.assertIn("--interface-package-only", args)
                    output = Path(args[-1])
                    output.write_bytes(b"native library code")
                    output.with_suffix(".ll").write_bytes(b"native library LLVM")
                    rows = []
                    for name in ["Data.Core", "CinchBaseObject"]:
                        doc = {"schema": 10, "module": name, "imports": [], "exports": {"values": []}}
                        rows.append({"module": name, "iface_hash": name + "-hash", "interface": doc})
                    metadata = {"schema": 1, "runtime_abi": 10, "word_size": 64, "endian": "little",
                                "reclaim": True, "self_describing": True, "target": "test-host",
                                "interfaces": rows, "units": [{"symbol": "CinchBaseObject.marker"}]}
                    data = pack([("Data.Core", "Data.Core-hash", bootstrap_objects.canonical(rows[0]["interface"]))],
                                metadata)
                    output.with_suffix(".cpk").write_bytes(data)
                return 0

            with patch.object(bootstrap, "ROOT", root), patch.object(bootstrap, "BUILD", directory / "build"), \
                    patch.object(bootstrap, "seed_inputs", side_effect=AssertionError("library builds must not read the seed lock")), \
                    patch.object(bootstrap_objects, "source_snapshot", return_value=snapshot), \
                    patch.object(bootstrap, "run", side_effect=run):
                with ThreadPoolExecutor(max_workers=4) as pool:
                    requests = [pool.submit(bootstrap_objects.provider, bootstrap) for _ in range(4)]
                    results = [request.result(timeout=10) for request in requests]
                provider = results[0]
                self.assertTrue(all(row == provider for row in results))
                self.assertEqual(len(calls), 3, "concurrent requests must share one construction")
                from pack_interfaces import packed_manifest
                self.assertEqual(packed_manifest(provider["interface_package"].read_bytes()), [("Data.Core", "Data.Core-hash")])
                self.assertEqual(provider["configuration"]["object_sha256"], bootstrap.file_hash(provider["object"]))
                self.assertEqual(provider["identity"]["artifacts"]["library.cpk"], bootstrap.file_hash(provider["interface_package"]))
                bootstrap_objects.provider(bootstrap)
                self.assertEqual(len(calls), 3)
                provider["object"].write_bytes(b"corrupted library code")
                bootstrap_objects.provider(bootstrap)
                self.assertEqual(len(calls), 6)
                provider["interface_package"].write_bytes(b"corrupted packed interface")
                bootstrap_objects.provider(bootstrap)
                self.assertEqual(len(calls), 9)

    def test_unsupported_library_abi_is_rejected_before_a_native_command(self):
        with tempfile.TemporaryDirectory() as temp:
            directory = Path(temp)
            root, _ = self.fixture(directory)
            lock_path = root / "compiler/pins/library-provider.lock.json"
            lock = bootstrap.read_json(lock_path)
            bootstrap.write_json(lock_path, {**lock, "runtime_abi": 99})
            with patch.object(bootstrap, "ROOT", root), \
                    patch.object(bootstrap, "run") as run:
                with self.assertRaisesRegex(bootstrap.BootstrapError, "unsupported or missing library producer lock"):
                    bootstrap_objects.provider(bootstrap)
                run.assert_not_called()

    def test_old_provider_cannot_change_the_compiler_target_abi(self):
        with tempfile.TemporaryDirectory() as temp:
            root, _ = self.fixture(Path(temp))
            (root / "compiler/Cinch.RuntimeAbi.cinch").write_bytes(bootstrap.runtime_abi_source(7))
            with patch.object(bootstrap, "ROOT", root), patch.object(bootstrap, "run") as run:
                with self.assertRaisesRegex(bootstrap.BootstrapError, "differs from the compiler's target ABI"):
                    bootstrap.collect_compiler_sources()
                with self.assertRaisesRegex(bootstrap.BootstrapError, "differs from the compiler's target ABI"):
                    bootstrap_objects.provider(bootstrap)
                run.assert_not_called()

    def test_compiler_contract_or_unit_cannot_hide_in_the_library_closure(self):
        with tempfile.TemporaryDirectory() as temp:
            directory = Path(temp)
            package = {"modules": [{"name": "Data.Core"}]}
            for metadata in [
                {"interfaces": [{"module": "Cinch.Infer", "interface": {"module": "Cinch.Infer"}}]},
                {"interfaces": [], "units": [{"symbol": "Cinch.Infer.infer"}]},
            ]:
                if not metadata["interfaces"]:
                    doc = {"module": "Data.Core", "imports": []}
                    bootstrap.write_json(directory / "library/build/Data.Core.cinchif", doc)
                    metadata["interfaces"] = [{"module": "Data.Core", "iface_hash": "hash", "interface": doc}]
                with self.assertRaises(bootstrap.BootstrapError):
                    bootstrap_objects.admitted_interface_identities(bootstrap, metadata, package)
            with self.assertRaisesRegex(bootstrap.BootstrapError, "compiler implementation"):
                bootstrap_objects.admitted_interface_identities(bootstrap, {}, {"modules": [{"name": "Cinch.Check"}]})

    def test_generated_units_are_library_dependencies(self):
        with tempfile.TemporaryDirectory() as temp:
            directory = Path(temp)
            doc = {"module": "Data.Core", "imports": []}
            bootstrap.write_json(directory / "library/build/Data.Core.cinchif", doc)
            generated = ["<builtin>.Fin", "Tuple.2@OT", "cinch.prim.eqChar",
                         "cinch.runtime.bytesGet", "__cinch.cpu_has_isa_10000"]
            metadata = {"interfaces": [{"module": "Data.Core", "iface_hash": "hash", "interface": doc}],
                        "units": [{"symbol": name} for name in generated]}
            package = {"modules": [{"name": "Data.Core"}]}
            rows = bootstrap_objects.admitted_interface_identities(bootstrap, metadata, package)
            self.assertEqual(rows, [("Data.Core", "hash")])
            for unknown in ("Tuple.Compiler.infer", "__cinch.other_helper", "__cinch.cpu_has_isa_unchecked"):
                with self.subTest(unknown=unknown), self.assertRaises(bootstrap.BootstrapError):
                    units = [*metadata["units"], {"symbol": unknown}]
                    bootstrap_objects.admitted_interface_identities(bootstrap, {**metadata, "units": units}, package)

    def test_source_pin_is_checked_even_for_an_existing_snapshot(self):
        with tempfile.TemporaryDirectory() as temp:
            directory = Path(temp)
            snapshot = directory / "library-sources" / ("a" * 64)
            snapshot.mkdir(parents=True)
            with patch.object(bootstrap, "BUILD", directory), \
                    patch.object(bootstrap, "seed_sources", return_value={"compiler/src/lib.rs": b"changed"}):
                with self.assertRaisesRegex(bootstrap.BootstrapError, "sources changed"):
                    bootstrap_objects.source_snapshot(bootstrap, {"source_sha256": "a" * 64})


if __name__ == "__main__":
    unittest.main()

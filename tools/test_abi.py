"""Negative controls for tools/abi.py. Run with python3 tools/test_abi.py."""
import contextlib
import csv
import io
import tempfile
import unittest
from pathlib import Path

import abi
import abi_signatures as sig


class Controls(unittest.TestCase):
    def setUp(self):
        scratch = abi.ROOT / "target"
        scratch.mkdir(exist_ok=True)
        directory = tempfile.TemporaryDirectory(dir=scratch)
        self.addCleanup(directory.cleanup)
        self.tmp = Path(directory.name)

    def test_c_and_cpp_prototypes(self):
        api = {"lua_probe": ("lua.h", "function", "fixed", "extern int (lua_probe)(int);")}
        cb = "typedef int (*lua_CB)(unsigned);"
        checks = sig.assertions(api, [("lua_CB", cb)])
        for language, compiler in abi.LANGS.items():
            with self.subTest(language=language):
                cmd = [*compiler, "-fsyntax-only", "-"]
                declarations = "extern int (lua_probe)(int);\n" + cb + "\n"
                abi.run(cmd, declarations + checks)
                for changed, label in [
                    (declarations.replace("(int);", "(long long);"), "lua_probe"),
                    (declarations.replace("(int);", "(int, ...);"), "lua_probe"),
                    (declarations.replace("unsigned", "int"), "lua_CB"),
                ]:
                    with self.assertRaisesRegex(SystemExit, label):
                        abi.run(cmd, changed + checks)

    def test_rust_item_and_ir(self):
        cmd = [*abi.RUSTC, "--edition=2024", "-Cpanic=abort", "-Cdebuginfo=2", "--emit=link,llvm-ir",
               "--crate-name", "test_abi", "--out-dir", self.tmp, "-"]
        source = sig.rust_witness(1, False) + r'''
#[unsafe(no_mangle)]
pub extern "C" fn lua_probe(arg: i32) -> i32 { arg }
#[unsafe(export_name = "rs_probe")]
pub extern "C" fn hidden(_: *mut *const i8, _: usize) -> i32 { 0 }
fn main() { abi_sig1("lua_probe", lua_probe); }
'''
        abi.run(cmd, source)
        ir = sig.read_ir(self.tmp / "test_abi.ll")
        observations = abi.run([self.tmp / "test_abi"]).splitlines()
        metadata = sig.helper_types(self.tmp / "test_abi.ll", {"rs_probe"})
        self.assertEqual(metadata, ["signature\trs_probe\ti32\t*mut *const i8\tusize"])
        with self.assertRaises(ValueError):
            sig.helper_types(self.tmp / "test_abi.ll", {"rs_absent"})
        ir.pop("rs_probe")

        def check(ty):
            expected = {"lua_probe": sig.Signature("i32", (ty,))}
            with contextlib.redirect_stdout(io.StringIO()):
                return sig.check(self.tmp, (expected, {}, {}, set(), ir, {}), observations, 64, abi.report)

        self.assertEqual(check("i32"), [])
        # LLVM i32 alone cannot distinguish the wrong signedness.
        self.assertEqual(check("u32"), ["lua_probe"])
        self.assertEqual(check("i64"), ["lua_probe"])
        with self.assertRaisesRegex(SystemExit, "E0308"):
            abi.run(cmd, source.replace('pub extern "C" fn', 'pub extern "Rust" fn'))

    def test_core_cannot_own_public_lua_entry(self):
        core = self.tmp / "core"
        core.mkdir()
        (core / "example.rs").write_text('unsafe extern "C" fn lua_probe() {}')
        prepared = ({"lua_probe": sig.Signature("()", ())}, {}, {}, set(), {}, {})
        with self.assertRaisesRegex(SystemExit, "lua_probe must be defined in src/c_api"):
            sig.rust_probes(self.tmp, prepared)

    def test_link_name_collision(self):
        cb = sig.Signature("i32", ("*mut lua_State",))
        imports = {"rs_probe": ("declare", cb)}
        ir = {"rs_probe": ("declare", sig.lower(cb))}
        prepared = ({}, {"lua_CFunction": cb}, imports, set(), ir, {})
        _, checks = sig.rust_probes(self.tmp, prepared)
        code = """
mod core { pub mod lstate { #[repr(C)] pub struct lua_State { value: i32 } } }
unsafe extern "C" {
    #[link_name = "rs_probe"]
    fn renamed(l: *mut crate::core::lstate::lua_State) -> i32;
}
""" + "\n".join(checks)
        cmd = [*abi.RUSTC, "--edition=2024", "-Dclashing-extern-declarations", "--emit=metadata",
               "--crate-name", "check_alias", "--crate-type=lib", "--out-dir", self.tmp, "-"]
        abi.run(cmd, code)
        with self.assertRaisesRegex(SystemExit, "rs_probe"):
            abi.run(cmd, code.replace("renamed(l: *mut", "renamed(l: *const"))

    def test_cli_opaque_state(self):
        proto = sig.Signature("i32", ("*mut lua_State", "u32"))
        cli = {"lua_probe": ("declare", sig.lower(proto))}
        prepared = ({"lua_probe": proto}, {}, {}, {"lua_probe"}, {}, cli)

        def check(receiver, number):
            row = f"cli\tlua_probe\ti32\t{receiver}\t{number}"
            with contextlib.redirect_stdout(io.StringIO()):
                return sig.check(self.tmp, prepared, [row], 64, abi.report)

        self.assertEqual(check("*mut core::ffi::c_void", "u32"), [])
        self.assertEqual(check("*const core::ffi::c_void", "u32"), ["lua_probe"])
        self.assertEqual(check("*mut core::ffi::c_void", "i32"), ["lua_probe"])

    def test_shim_abi_and_direction(self):
        signature = sig.Signature("i32", ("*mut lua_State", "bool"))
        helpers = {"rs_probe": ("define", signature)}
        path = self.tmp / "shim.ll"
        valid = "define i32 @rs_probe(ptr %arg, i1 zeroext %flag) unnamed_addr {"

        def check(line, cli=None):
            path.write_text(line)
            prepared = ({}, {}, helpers, set(), sig.read_ir(path), cli or {})
            with contextlib.redirect_stdout(io.StringIO()):
                rows = ["signature\trs_probe\ti32\t*mut lua_State\tbool"]
                return sig.check(self.tmp, prepared, rows, 64, abi.report)

        self.assertEqual(check(valid), [])
        for wrong in [
            valid.replace("define", "declare"),
            valid.replace("i1 zeroext", "i1"),
            valid.replace("i1 zeroext", "i32"),
            valid.replace("i32 @", "x86_stdcallcc i32 @"),
            "",
        ]:
            self.assertEqual(check(wrong), ["rs_probe"])
        wrong_cli = {"rs_probe": ("declare", sig.Signature("i32", ("ptr", "i32")))}
        self.assertEqual(check(valid, wrong_cli), ["rs_probe"])

    def test_measurements(self):
        offset = ("offset", "lua_Debug.short_src")
        release = ("value", "LUA_VERSION_RELEASE_NUM")
        writer = ("size", "lua_Writer")
        baseline = {offset: 72, release: 50501, writer: 8}
        headers = [baseline.copy() for _ in range(4)]

        def check(source, runtime):
            with contextlib.redirect_stdout(io.StringIO()):
                return abi.compare_layout(self.tmp, headers, source, runtime)

        self.assertEqual(check({offset: 72}, {release: 50501}), [])
        with (self.tmp / "layout.csv").open() as f:
            rows = {r["item"]: r for r in csv.DictReader(f)}
        self.assertEqual(rows["lua_Writer"]["status"], "C-shim-only")
        self.assertEqual(rows["lua_Writer"]["rust_source"], "")
        self.assertEqual(rows["lua_Writer"]["rust_runtime"], "")
        self.assertEqual(check({offset: 80}, {release: 50501}), [offset])
        self.assertEqual(check({}, {release: 50501}), [offset])
        self.assertEqual(check({offset: 72}, {}), [release])
        self.assertEqual(check({offset: 72}, {release: 50500}), [release])
        headers[-1][offset] += 8
        self.assertEqual(check({offset: 72}, {release: 50501}), [offset])
        with self.assertRaises(ValueError):
            abi.values("size item 8\nsize item 4\n")

    def test_unsupported_types_fail_closed(self):
        with self.assertRaises(ValueError):
            sig.rust_type("core::option::Option<i32>", 64)
        with self.assertRaises(ValueError):
            sig.c_type("unsigned long", {"unsigned": "u32"})
        self.assertEqual(sig.c_type("const char *const names[]", {"char": "i8"}), "*const *const i8")
        self.assertEqual(sig.rust_type("isize", 32), "i32")


if __name__ == "__main__":
    unittest.main()

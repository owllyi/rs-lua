"""Inventory a native Lua 5.5.1 build without treating exports as API tests.

Run after cargo build --locked --release --lib --no-default-features --features c-api:
    python3 tools/abi.py "$LUA_SRC"
Use --strict to require an exact export set. Header, source signature,
layout and smoke checks must always pass. The LLVM checks target native
Linux x86-64 with the project's rustc. Use CC, CXX, NM, RUSTC and CPPFLAGS
to choose host tools. Run python3 tools/test_abi.py for negative controls.
"""
import argparse
import csv
import os
import re
import shlex
import shutil
import subprocess
import tempfile
from collections import defaultdict
from pathlib import Path

import abi_signatures as sig

ROOT = Path(__file__).resolve().parents[1]
INC = ROOT / "src/c_api/include"
CC = shlex.split(os.getenv("CC", "cc"))
CXX = shlex.split(os.getenv("CXX", "c++"))
NM = shlex.split(os.getenv("NM", "nm"))
RUSTC = shlex.split(os.getenv("RUSTC", "rustc"))
FLAGS = shlex.split(os.getenv("CPPFLAGS", ""))
LANGS = {"c11": [*CC, "-std=c11", "-x", "c"],
         "cpp17": [*CXX, "-std=c++17", "-x", "c++"]}
PUBLIC = r"lua(?:_|L_|open_)[A-Za-z0-9_]+"
HEADERS = ("lua.h", "lauxlib.h", "lualib.h", "luaconf.h")
INCLUDES = """#ifdef __cplusplus
#include <lua.hpp>
#define ALIGN alignof
#else
#include <lua.h>
#include <lauxlib.h>
#include <lualib.h>
#define ALIGN _Alignof
#endif
#include <stdio.h>
#include <string.h>
"""


def run(argv, source=None):
    result = subprocess.run(argv, input=source, text=True, capture_output=True, timeout=90)
    if result.returncode:
        raise SystemExit(f"{shlex.join(map(str, argv))} exited {result.returncode}\n"
                         f"{result.stdout}{result.stderr}")
    return result.stdout


def report(path, columns, rows):
    with path.open("w", newline="") as f:
        writer = csv.writer(f, lineterminator="\n")
        writer.writerow(columns.split())
        writer.writerows(rows)


def headers(folder):
    # Let the real preprocessor choose active branches. Preserve line markers
    # for ownership: luaL_openselectedlibs, for example, is in lualib.h.
    text = run([*LANGS["c11"], "-I", folder, *FLAGS, "-E", "-dD", "-"], INCLUDES)
    parts = defaultdict(list)
    macros = {}
    current = None
    for line in text.splitlines():
        if mark := re.match(r'^#\s*\d+\s+"([^"]+)"', line):
            current = Path(mark[1]).name
        elif current in HEADERS:
            if macro := re.match(rf"#define ({PUBLIC})(\([^)]*\))\s*(.*)", line):
                macros[macro[1]] = (current, macro[2], macro[3])
            elif undef := re.match(rf"#undef ({PUBLIC})\b", line):
                macros.pop(undef[1], None)
            elif not line.startswith("#"):
                parts[current].append(line)
    public = {}
    # Lua's headers parenthesize function names. Parse complete declarations,
    # including multiline argument lists and va_list, keeping macro-only names out.
    function = re.compile(rf"\bextern [^;{{}}]+?\(({PUBLIC})\) *\(([^;{{}}]*)\);")
    data = re.compile(rf"\bextern [^;{{}}()]+? ({PUBLIC})\s*\[\s*\];")
    for header, lines in parts.items():
        body = " ".join(" ".join(lines).split())
        for m in function.finditer(body):
            form = "variadic" if "..." in m[2] else "va_list" if "va_list" in m[2] else "fixed"
            public[m[1]] = (header, "function", form, m[0])
        for m in data.finditer(body):
            public[m[1]] = (header, "data", "", m[0])
    if not public or "lua_ident" not in public or "luaL_openlibs" not in macros:
        raise SystemExit(f"cannot extract Lua 5.5 declarations from {folder}")
    return public, macros


def symbols(archive):
    # GNU nm -P groups each archive member under an "archive[member]:" line.
    # Ignore private Lua internals, shim helpers, Rust support, and imports.
    globals_ = defaultdict(list)
    module = ""
    for line in run([*NM, "-P", "-g", "--defined-only", archive]).splitlines():
        if m := re.search(r"\[([^]]+)\]:$", line):
            module = Path(m[1]).stem
        elif m := re.match(rf"^({PUBLIC})\s+(\w)\b", line):
            globals_[m[1]].append((m[2], module))
    if not globals_:
        raise SystemExit(f"no public Lua definitions in {archive}")
    return globals_


def check_symbols(out, api, official, rust):
    common, gaps, errors = set(), set(), set()
    groups = defaultdict(list)
    rows = []
    for name in sorted(api.keys() | official.keys() | rust.keys()):
        header, kind, form, decl = api.get(name, ("", "", "", ""))
        ref = official.get(name, [])
        impl = rust.get(name, [])
        module = ref[0][1] if ref else "undeclared"
        left, right = ("".join(t for t, _ in items) for items in (ref, impl))
        valid = "TWIi" if kind == "function" else "RDBSGV"
        if name not in api:
            status = "undeclared-reference" if ref else "extra"
        elif len(ref) != 1 or left not in valid:
            status = "reference-error"
        elif not impl:
            status = "missing"
        elif len(impl) > 1:
            status = "duplicate"
        elif right not in valid:
            status = "wrong-kind"
        else:
            status = "present"
        if status == "present":
            common.add(name)
        elif status in ("missing", "extra"):
            gaps.add(name)
        else:
            errors.add(name)
        groups[header, module, kind].append((name, status))
        rows.append([header, module, name, kind, form, left, right, status, decl])
    report(out / "symbols.csv", "header module name kind call reference_nm rust_nm status declaration", rows)
    summary = []
    for (header, module, kind), items in sorted(groups.items()):
        present = sum(status == "present" for _, status in items)
        missing = [name for name, status in items if status == "missing"]
        extra = [name for name, status in items if status == "extra"]
        declared = sum(name in api for name, _ in items)
        summary.append([header, module, kind, declared, present, " ".join(missing), " ".join(extra)])
        print(f"{module:12} {kind or 'extra':8} {present:3}/{declared:<3}",
              " ".join(f"{status}={name}" for name, status in items if status != "present"))
    report(out / "modules.csv", "header module kind declared present missing extra", summary)
    for kind in ("function", "data"):
        names = {n for n, d in api.items() if d[1] == kind}
        print(f"{kind}: {len(common & names)}/{len(names)} present")
    return common, gaps, errors


def check_macros(out, api, macros, common):
    # These are syntactic references, not coverage. Calls via macro arguments
    # such as f in luaL_opt cannot be inferred here.
    def required(name, seen):
        if name in seen:
            return set()
        if name in api:
            return {name}
        seen.add(name)
        names = re.findall(rf"\b({PUBLIC})\s*\(", macros[name][2])
        return set().union(*(required(n, seen) for n in names if n in api or n in macros))

    rows = []
    for name, (header, params, body) in sorted(macros.items()):
        refs = required(name, set())
        rows.append([header, name, params, body, " ".join(sorted(refs)), " ".join(sorted(refs - common))])
    report(out / "macros.csv", "header name parameters expansion references missing_references", rows)
    print(f"{len(rows)} active function-like macros including luaconf.h helpers, excluded from exports.")


TYPES = """int unsigned size_t va_list void* lua_State* lua_Integer lua_Unsigned lua_Number
lua_KContext lua_CFunction lua_KFunction lua_Reader lua_Writer lua_Alloc lua_WarnFunction lua_Hook"""
STRUCTS = {
    "lua_Debug": """event name namewhat what source srclen currentline linedefined lastlinedefined
                    nups nparams isvararg extraargs istailcall ftransfer ntransfer short_src i_ci""",
    "luaL_Reg": "name func",
    "luaL_Buffer": "b size n L init init.b",
    "luaL_Stream": "f closef",
}
VALUES = """LUA_VERSION_NUM LUA_VERSION_RELEASE_NUM LUA_IDSIZE LUA_EXTRASPACE LUAL_BUFFERSIZE
LUAL_NUMSIZES LUA_N2SBUFFSZ LUA_MINSTACK LUA_REGISTRYINDEX LUA_RIDX_GLOBALS LUA_RIDX_MAINTHREAD
LUA_MULTRET LUA_NUMTYPES LUA_TNONE LUA_TNIL LUA_TBOOLEAN LUA_TLIGHTUSERDATA LUA_TNUMBER
LUA_TSTRING LUA_TTABLE LUA_TFUNCTION LUA_TUSERDATA LUA_TTHREAD LUA_OK LUA_YIELD LUA_ERRRUN
LUA_ERRSYNTAX LUA_ERRMEM LUA_ERRERR LUA_ERRFILE"""


def c_layout():
    code = [INCLUDES, r"""
#define TYPE(t) printf("size %s %zu\nalign %s %zu\n", #t, sizeof(t), #t, ALIGN(t))
#define MEMBER(t,m) printf("offset %s.%s %zu\nsize %s.%s %zu\n", \
                           #t, #m, offsetof(t,m), #t, #m, sizeof(((t*)0)->m))
#define VALUE(v) printf("value %s %lld\n", #v, (long long)(v))
int main(void) {
"""]
    code += [f"TYPE({name});" for name in [*TYPES.split(), *STRUCTS]]
    code += [f"MEMBER({t},{m});" for t, fields in STRUCTS.items() for m in fields.split()]
    code += [f"VALUE({name});" for name in VALUES.split()]
    return "\n".join([*code, "return 0; }"])


def rust_layout(tmp, prepared):
    # Compile the actual Rust modules in a temporary copy. Add probes *inside*
    # modules so private layouts can be measured without changing visibility
    # or maintaining a second hand-written mirror of the C declarations.
    src = tmp / "src"
    shutil.copytree(ROOT / "src", src)
    _, callbacks, helpers, _, _, _ = prepared
    probes, witnesses = sig.rust_probes(src, prepared)
    modules = {
        "ffi/lua": {name: name for name in [*TYPES.split(), *STRUCTS]},
        "ffi/bridge": {"lua_Reader": "lua_Reader"},
        "core/lhooks": {"lua_Debug": "lua_Debug", "lua_Hook": "Hook"},
        "libs/lauxlib": {name: name for name in STRUCTS if name.startswith("luaL_")},
        "libs/lbuffer": {"luaL_Buffer": "luaL_Buffer"},
        "libs/lregister": {"luaL_Reg": "luaL_Reg"},
        "libs/liolib": {"luaL_Stream": "luaL_Stream"},
    }
    # Measure the underlying Rust types actually used by lua_rawlen, integer
    # continuations, the numeric formatter and the two opaque state blocks.
    extra = {
        "ffi/lua": r"""
            crate::abi_type::<std::ffi::c_int>("int");
            crate::abi_type::<std::ffi::c_uint>("unsigned");
            crate::abi_type::<*mut c_void>("void*");
            fn context<T>(_: Option<unsafe extern "C" fn(*mut lua_State, c_int, T) -> c_int>) {
                crate::abi_type::<T>("lua_KContext");
            }
            context(None::<lua_KFunction>);
        """,
        "c_api/value": r"""
            fn result<T>(key: &str, _: unsafe extern "C" fn(*mut lua_State, c_int) -> T) {
                crate::abi_type::<T>(key);
            }
            result("lua_Unsigned", lua_rawlen);
            fn length<T>(_: unsafe extern "C" fn(*mut lua_State, *const c_char) -> T) {
                crate::abi_type::<T>("size_t");
            }
            length(lua_stringtonumber);
            fn capacity<const N: usize>(_: fn(TValue, &mut [u8; N]) -> Option<usize>) -> usize { N }
            println!("value LUA_N2SBUFFSZ {}", capacity(TValue::luaO_tostringbuff));
        """,
        "core/lstate": r"""
            // Universe.main and secondary threads both use ThreadBlock.
            let extra = std::mem::offset_of!(ThreadBlock, thread)
                      - std::mem::offset_of!(ThreadBlock, extra);
            println!("value LUA_EXTRASPACE {}", extra);
            let slot = std::mem::MaybeUninit::<SharedState>::uninit();
            fn length<T, const N: usize>(_: *const [T; N]) -> usize { N }
            let tables = unsafe { &raw const (*slot.as_ptr()).mt };
            println!("value LUA_NUMTYPES {}", length(tables));
        """,
        "core/lhooks": r"""
            fn capacity<const N: usize>(_: *const [u8; N]) -> usize { N }
            let debug = std::mem::MaybeUninit::<lua_Debug>::uninit();
            let name = unsafe { &raw const (*debug.as_ptr()).short_src };
            println!("value LUA_IDSIZE {}", capacity(name));
        """,
        "libs/lcheck": """crate::abi_type::<VaList<'static>>("va_list");""",
        "libs/loadfile": 'println!("value LUA_ERRFILE {}", LUA_ERRFILE);',
        "libs/lbuffer": 'println!("value LUAL_BUFFERSIZE {}", LUAL_BUFFERSIZE);',
    }
    main = [*witnesses, r"""
        fn abi_type<T>(key: &str) {
            println!("size {} {}", key, std::mem::size_of::<T>());
            println!("align {} {}", key, std::mem::align_of::<T>());
        }
        fn main() {
    """]
    for module in sorted(modules.keys() | extra.keys() | probes.keys()):
        candidates = modules.get(module, {})
        file = src / (module + ".rs")
        if not file.exists():
            continue
        text = file.read_text()
        declared = set(re.findall(r"\b(?:struct|union|type)\s+(\w+)", text))
        types = {key: ty for key, ty in candidates.items() if ty in declared}
        code = ["pub(super) fn abi_layout() {", extra.get(module, ""), *probes.get(module, [])]
        if module == "ffi/lua":
            types["lua_State*"] = "*mut crate::core::lstate::lua_State"
            names = set(re.findall(r"\bpub(?:\(crate\))?\s+const\s+(\w+)", text))
            code += [f'println!("value {k} {{}}", {k});' for k in VALUES.split() if k in names]
        for key, ty in types.items():
            code.append(f'crate::abi_type::<{ty}>("{key}");')
            if key in callbacks:
                code.append(f'println!("callback\\t{key}\\t{{}}", std::any::type_name::<{ty}>());')
            if key in STRUCTS:
                # Project raw field pointers into aligned storage. No reads,
                # references or assumptions about valid field values are needed.
                code.append(f"{{ let slot = std::mem::MaybeUninit::<{ty}>::uninit();")
                code.append("fn width<T>(_: *const T) -> usize { std::mem::size_of::<T>() }")
                for field in STRUCTS[key].split():
                    if not re.search(rf"\b{re.escape(field.split('.')[0])}\s*:", text):
                        continue
                    code.append(f'println!("offset {key}.{field} {{}}", std::mem::offset_of!({ty}, {field}));')
                    code.append(f'println!("size {key}.{field} {{}}", '
                                f'width(unsafe {{ &raw const (*slot.as_ptr()).{field} }}));')
                code.append("}")
        group, child = module.split("/")
        with file.open("a") as f:
            f.write("\n" + "\n".join([*code, "}"]) + "\n")
        with (file.parent / "mod.rs").open("a") as f:
            f.write(f"\npub(crate) fn abi_{child}() {{ {child}::abi_layout(); }}\n")
        main.append(f"crate::{group}::abi_{child}();")
    root = src / "lib.rs"
    with root.open("a") as f:
        f.write("\n" + "\n".join([*main, "}"]) + "\n")
    exe = tmp / "rust-layout"
    run([*RUSTC, "--edition=2024", "--cfg", 'feature="c-api"', "-Cpanic=abort",
         "--crate-name", "abi_layout", "-Dclashing-extern-declarations",
         "-C", f"link-arg={tmp / 'protect.o'}", "-o", exe, root])
    raw = run([exe]).splitlines()
    names = {name for name, (role, _) in helpers.items() if role == "define"}
    types = sig.helper_types(tmp / "rs_lua.ll", names)
    types.extend(sig.cli_types(tmp, prepared, RUSTC, run))
    metrics = []
    for row in raw:
        (types if row.startswith(("signature\t", "callback\t")) else metrics).append(row)
    return values("\n".join(metrics)), types


def values(raw):
    result = {}
    for kind, item, number in map(str.split, raw.splitlines()):
        if (kind, item) in result:
            raise ValueError(f"duplicate ABI measurement: {kind} {item}")
        result[kind, item] = int(number)
    return result


def header_layout(tmp, reference):
    readings = []
    for folder in (reference, INC):
        for compiler in LANGS.values():
            exe = tmp / "header-layout"
            run([*compiler, "-I", folder, *FLAGS, "-Wall", "-Wextra", "-Werror", "-", "-o", exe], c_layout())
            readings.append(values(run([exe])))
    return readings


# Only these library values require running an embedded host after the
# compile-time and source layout checks pass. Never infer them from headers.
RUNTIME_KEYS = {("value", item) for item in (
    "LUA_VERSION_RELEASE_NUM", "LUA_ERRSYNTAX", "LUA_RIDX_MAINTHREAD",
    "LUA_RIDX_GLOBALS", "LUAL_NUMSIZES"
)}


def compare_layout(out, readings, rust, runtime=None):
    rows, errors = [], []
    preflight = runtime is None
    runtime = {} if preflight else runtime
    for key in sorted(set().union(*readings, rust, runtime)):
        row = [values_.get(key) for values_ in readings]
        measured = [data[key] for data in (rust, runtime) if key in data]
        if None in row or len(set(row + measured)) != 1:
            status = "mismatch"
            errors.append(key)
        elif key in rust:
            status = "source-match"
        elif key in runtime:
            status = "runtime-match"
        elif preflight and key in RUNTIME_KEYS:
            status = "pending-runtime"
        elif key[1] == "lua_Writer" and key[0] in ("size", "align"):
            # Only the C lua_dump adapter receives or calls this writer. It
            # has no Rust typedef. The smoke test exercises a real callback.
            status = "C-shim-only"
        else:
            status = "unverified"
            errors.append(key)
        rows.append([*key, *row, rust.get(key), runtime.get(key), status])
    if readings[0].get(("value", "LUA_VERSION_RELEASE_NUM")) != 50501:
        errors.append("expected Lua 5.5.1")
    report(out / "layout.csv",
           "metric item official_c official_cpp include_c include_cpp rust_source rust_runtime status", rows)
    if not preflight or errors:
        print(f"{len(rows)} header measurements, {len(rust)} Rust source probes, "
              f"{len(runtime)} runtime probes, {sum(r[-1] == 'C-shim-only' for r in rows)} C shim only, "
              f"{len(errors)} errors.")
    return errors


SMOKE = (ROOT / "tools/abi_smoke.c").read_text()


def check_hosts(out, tmp, common, archives):
    # Take addresses in a separate translation unit. These relocations test
    # linkability only. Keep the smoke program's actual imports separate.
    refs = INCLUDES + "\n".join(f"__typeof__(&({n})) volatile ref_{n} = &({n});" for n in sorted(common))
    rows, runtime = [], {}
    for lang, compiler in LANGS.items():
        objects = []
        for stem, source in (("refs", refs), ("smoke", SMOKE)):
            obj = tmp / f"{stem}.o"
            run([*compiler, "-I", INC, *FLAGS, "-Wall", "-Wextra", "-Werror",
                 "-c", "-", "-o", obj], source)
            objects.append(obj)
            imports = set(re.findall(rf"^({PUBLIC})\s+U\b", run([*NM, "-P", "-u", obj]), re.M))
            if stem == "refs" and imports != common:
                raise SystemExit(f"{lang} missing or extra symbol references: {sorted(imports ^ common)}")
        if imports - common:
            raise SystemExit(f"missing smoke dependencies {sorted(imports - common)}. Build with c-api.")
        for tag, archive in archives.items():
            exe = tmp / f"{lang}-{tag}"
            run([*(CC if lang == "c11" else CXX), *objects, archive, "-ldl", "-lm", "-lpthread", "-o", exe])
            runtime[lang, tag] = values(run([exe]))
            rows.append([lang, tag, len(common), "passed", " ".join(sorted(imports))])
        print(f"{lang}: linked {len(common)} shared names against each archive. "
              f"Smoke probe passed, {len(imports)} direct API imports.")
    report(out / "hosts.csv", "language archive linked_names smoke smoke_imports", rows)
    report(out / "runtime.csv", "language archive metric item value",
           [[lang, tag, *key, value] for (lang, tag), data in runtime.items()
            for key, value in sorted(data.items())])
    actual = runtime["c11", "rust"]
    if actual.keys() != RUNTIME_KEYS or any(result != actual for result in runtime.values()):
        raise SystemExit(f"runtime probes incomplete or inconsistent: {runtime}")
    return actual


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("lua_src", nargs="?", type=Path, default=os.getenv("LUA_SRC"))
    parser.add_argument("--rust-lib", type=Path, default=ROOT / "target/release/librs_lua.a")
    parser.add_argument("--out", type=Path, default=ROOT / "target/abi")
    parser.add_argument("--strict", action="store_true", help="also fail on missing/extra exports")
    args = parser.parse_args()
    if not args.lua_src:
        parser.error("pass the Lua 5.5.1 src directory or set LUA_SRC")
    ref = args.lua_src.resolve()
    if ref.is_file():
        ref = ref.parent
    archives = {"official": ref / "liblua.a", "rust": args.rust_lib.resolve()}
    for archive in archives.values():
        if not archive.is_file():
            parser.error(f"missing {archive}, build both static libraries first")
    out = args.out
    out.mkdir(parents=True, exist_ok=True)
    api, macros = headers(INC)
    if (api, macros) != headers(ref):
        raise SystemExit("active declarations or macro definitions differ from the reference headers")
    common, gaps, errors = check_symbols(out, api, *(symbols(path) for path in archives.values()))
    check_macros(out, api, macros, common)
    scratch = ROOT / "target"
    scratch.mkdir(exist_ok=True)
    with tempfile.TemporaryDirectory(dir=scratch) as folder:
        tmp = Path(folder)
        prepared = sig.prepare(ROOT, tmp, ref, api, INCLUDES, (CC, CXX, RUSTC, NM, FLAGS), run)
        readings = header_layout(tmp, ref)
        rust, observations = rust_layout(tmp, prepared)
        layout_errors = compare_layout(out, readings, rust)
        pointer_bits = 8 * readings[0]["size", "void*"]
        signature_errors = sig.check(out, prepared, observations, pointer_bits, report)
        if layout_errors or signature_errors:
            raise SystemExit(f"incompatible layout {layout_errors}, signatures {signature_errors}")
        runtime = check_hosts(out, tmp, common, archives)
        if failures := compare_layout(out, readings, rust, runtime):
            raise SystemExit(f"incompatible runtime values: {failures}")
    print(f"CSV files in {out}. Type and IR checks describe the current sources. "
          "Archive links and smoke calls do not establish complete behavioral parity.")
    if errors or (args.strict and gaps):
        raise SystemExit(f"symbol errors: {sorted(errors)}, missing/extra: {len(gaps)}")


if __name__ == "__main__":
    main()

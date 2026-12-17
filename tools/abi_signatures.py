"""Compiler-backed checks for the native Lua ABI. No Lua code is loaded here.

The C/C++ checks use the active reference prototypes. For Rust entries we
also ask rustc to infer the type of the actual extern "C" function item.
LLVM IR covers call shapes across generated shims in both directions. For
Rust-defined helpers, compiler debug metadata records source-level types
even for macro-generated symbols with a different Rust identifier. Opaque
IR pointers alone cannot check their pointee types or signedness.
"""
import re
from typing import NamedTuple


class Signature(NamedTuple):
    result: str
    args: tuple

    def __str__(self):
        return f"({', '.join(self.args)}) -> {self.result}"


def assertions(api, callbacks=()):
    # Parenthesizing & (name) also prevents expansion of function-like macros.
    code = [r"""
#ifdef __cplusplus
#include <type_traits>
#define CHECK_API(n) static_assert(std::is_same<decltype(&(n)), want_##n>::value, #n)
#else
#define CHECK_API(n) _Static_assert(_Generic(&(n), want_##n: 1, default: 0), #n)
#endif
"""]
    for name, (_, kind, _, prototype) in api.items():
        if kind == "function":
            decl = prototype.replace("extern ", "typedef ", 1)
            code.append(decl.replace(f"({name})", f"(*want_{name})", 1))
            code.append(f"CHECK_API({name});")
    for name, declaration in callbacks:
        code.append(declaration.replace(f"(*{name})", f"(*want_{name})", 1))
        code.extend(["#ifdef __cplusplus",
                     f'static_assert(std::is_same<{name}, want_{name}>::value, "{name}");',
                     "#else",
                     f'_Static_assert(_Generic(({name})0, want_{name}:1, default:0), "{name}");',
                     "#endif"])
    return "\n".join(code)


# Measure the actual host typedefs rather than hard-coding LP64.
SCALARS = r"""
#include <limits.h>
#ifdef __cplusplus
#include <type_traits>
#define KIND(t) (std::is_floating_point<t>::value ? 'f' : std::is_signed<t>::value ? 'i' : 'u')
#else
#define KIND(t) _Generic((t)0, float: 'f', double: 'f', long double: 'f', \
    char: CHAR_MIN < 0 ? 'i' : 'u', unsigned char: 'u', unsigned short: 'u', \
    unsigned: 'u', unsigned long: 'u', unsigned long long: 'u', default: 'i')
#endif
#define SHOW(t) printf("%s\t%c%zu\n", #t, KIND(t), sizeof(t) * CHAR_BIT)
int main(void) {
  SHOW(int); SHOW(unsigned); SHOW(char); SHOW(unsigned char); SHOW(size_t);
  SHOW(lua_Integer); SHOW(lua_Unsigned); SHOW(lua_KContext); SHOW(lua_Number);
  return 0;
}
"""


def c_type(decl, types):
    """Lua's preprocessed declarations use typedefs for all callbacks."""
    tokens = re.findall(r"\w+|\*|\[\s*\]|\.\.\.", decl)
    if not tokens or "".join(tokens).replace(" ", "") != "".join(decl.split()):
        raise ValueError(f"unsupported C declarator: {decl}")
    const = tokens[0] == "const"
    if const:
        tokens.pop(0)
    if not tokens:
        raise ValueError(f"missing C type: {decl}")
    base = tokens.pop(0)
    if base == "unsigned" and tokens[:1] == ["char"]:
        base += " " + tokens.pop(0)
    if base in types:
        ty = types[base]
    elif base in {"void", "lua_State", "lua_Debug", "luaL_Reg", "luaL_Buffer", "va_list", "..."}:
        ty = base
    elif base == "_Bool":
        ty = "bool"
    else:
        raise ValueError(f"unknown C type: {decl}")
    named = False
    for token in tokens:
        if token == "*" or token.startswith("["):
            ty = ("*const " if const else "*mut ") + ty
            const = False
        elif token == "const":
            const = True
        elif not named and re.fullmatch(r"[A-Za-z_]\w*", token) and token not in {
                "unsigned", "signed", "long", "short", "double", "volatile", "restrict"}:
            named = True
        else:
            raise ValueError(f"unsupported C type: {decl}")
    return ty


def c_signature(result, args, types):
    args = [] if args.strip() == "void" else args.split(",")
    return Signature(c_type(result, types), tuple(c_type(arg, types) for arg in args))


CALLBACK = re.compile(r"\btypedef\s+([^;{}()]+?)\(\*(lua_\w+)\)\s*\(([^;{}()]*)\);")


def c_signatures(api, preprocessed, scalars):
    callbacks, public, helpers = {}, {}, {}
    types = dict(scalars)
    # The shim translation unit includes the actual Lua headers and every
    # generated helper. Use the preprocessor to expand registration macros.
    for m in CALLBACK.finditer(preprocessed):
        callbacks[m[2]] = c_signature(m[1], m[3], types)
        types[m[2]] = "C" + str(callbacks[m[2]])
    for name, (_, kind, _, prototype) in api.items():
        if kind != "function":
            continue
        m = re.fullmatch(rf"extern (.*?)\({name}\)\s*\((.*)\);", prototype)
        if not m:
            raise ValueError(f"unsupported function declaration: {prototype}")
        public[name] = c_signature(m[1], m[2], types)
    helper = re.compile(
        r"(?:^|(?<=[;{}]))\s*(extern\s+)?(void\s*\*|const\s+char\s*\*|int|lua_\w+\s*\*?|void)"
        r"\s*(rs_\w+)\s*\(([^(){};]*)\)\s*([;{])"
    )
    for m in helper.finditer(preprocessed):
        role = "define" if m[5] == ";" else "declare"  # direction as seen by Rust
        item = role, c_signature(m[2], m[4], types)
        if helpers.setdefault(m[3], item) != item:
            raise ValueError(f"inconsistent shim declaration: {m[3]}")
    return public, callbacks, helpers


def rust_type(ty, pointer_bits):
    # This API uses Rust's nullable Option representation for function pointers.
    if ty.startswith(("core::option::Option<", "Option<")):
        ty = ty[ty.index("<") + 1:-1]
        if not ty.startswith(('unsafe extern "C" fn(', 'extern "C" fn(')):
            raise ValueError(f"unsupported nullable type {ty}")
    if re.fullmatch(r"&mut (?:core::ffi::)?(?:va_list::)?VaList(?:<'_>)?", ty):
        return "*mut va_list"
    if ty.startswith(("*mut ", "*const ")):
        qualifier, rest = ty.split(" ", 1)
        return qualifier + " " + rust_type(rest, pointer_bits)
    if m := re.fullmatch(r'(?:unsafe )?extern "C" fn\(([^()]*)\)(?: -> (.+))?', ty):
        result = rust_type(m[2] or "()", pointer_bits)
        args = tuple(rust_type(a, pointer_bits) for a in m[1].split(", ") if a)
        return "C" + str(Signature(result, args))
    if ty in ("isize", "usize"):
        return f"{ty[0]}{pointer_bits}"
    if ty in ("()", "core::ffi::c_void"):
        return "void"
    if re.fullmatch(r"[iuf]\d+|bool", ty):
        return ty
    if ty.rsplit("::", 1)[-1] in {"lua_State", "lua_Debug", "luaL_Reg", "luaL_Buffer"}:
        return ty.rsplit("::", 1)[-1]
    raise ValueError(f"unsupported Rust ABI type {ty}")


def rust_witness(arity, variadic):
    """Infer each type from the real function item. Never call the item."""
    args = [f"A{i}" for i in range(arity)]
    suffix = "v" if variadic else ""
    params = ", ".join([*args, "..."] if variadic else args)
    generic = ", ".join(["R", *args])
    probes = ", ".join(f"std::any::type_name::<{t}>()" for t in ["R", *args])
    return f'''fn abi_sig{arity}{suffix}<{generic}>(name: &str,
            _: unsafe extern "C" fn({params}) -> R) {{
        println!("signature\\t{{}}\\t{{}}", name, [{probes}].join("\\t"));
    }}'''


def witness_call(name, sig, witnesses):
    variadic = sig.args[-1:] == ("...",)
    arity = len(sig.args) - int(variadic)
    witnesses.add((arity, variadic))
    method = f"abi_sig{arity}" + ("v" if variadic else "")
    return f'crate::{method}("{name}", {name});'


def callback_imports(prepared):
    _, callbacks, helpers, _, lib, _ = prepared
    return {name for name, (role, proto) in helpers.items()
            if role == "declare" and name in lib and proto == callbacks.get("lua_CFunction")}


def rust_probes(src, prepared):
    """Generate checks within the temporary module copies to reach private items."""
    public, _, helpers, shim, lib, _ = prepared
    direct = {n: t for n, t in public.items() if n not in shim}
    imports = callback_imports(prepared)
    direct.update({n: t for n, (role, t) in helpers.items()
                   if role == "declare" and n in lib and n not in imports})
    modules, witnesses, seen = {}, set(), set()
    for file in src.glob("*/*.rs"):
        if file.parent.name == "cli":
            continue
        module = file.relative_to(src).with_suffix("").as_posix()
        top_level = r'^(?:pub(?:\([^)]*\))? )?(?:unsafe )?extern "C" fn\s+(\w+)\s*\('
        text = file.read_text()
        names = re.findall(top_level, text, re.M)
        for block in re.findall(r'^unsafe extern "C" \{(.*?)^\}', text, re.S | re.M):
            names.extend(re.findall(r"\bfn (rs_\w+)\(", block))
        for name in names:
            if name in direct:
                if name in public and name.startswith("lua_") and file.parent.name != "c_api":
                    raise SystemExit(f"{module}: public {name} must be defined in src/c_api")
                seen.add(name)
                modules.setdefault(module, []).append(witness_call(name, direct[name], witnesses))
    if seen != direct.keys():
        raise SystemExit(f"cannot inspect Rust extern C items: {sorted(direct.keys() - seen)}")
    # The C wrappers are imported under many macro-generated Rust names.
    # Redeclare the active link names in the probe crate. rustc's
    # clashing_extern_declarations lint compares the real declarations,
    # including any #[link_name] aliases, against lua_CFunction's signature.
    code = [rust_witness(*args) for args in sorted(witnesses)]
    code.extend(["mod abi_imports { use crate::core::lstate::lua_State;",
                 '#[allow(improper_ctypes)] unsafe extern "C" {'])
    code.extend(f"fn {name}(_: *mut lua_State) -> std::ffi::c_int;" for name in sorted(imports))
    code.append("} }")
    return modules, code


def cli_types(tmp, prepared, rustc, run):
    # Compile the copied CLI as a module so its original main is never run.
    public, _, helpers, _, _, cli = prepared
    calls, witnesses = [], set()
    for name in sorted(cli):
        proto = public[name] if name in public else helpers[name][1]
        calls.append(witness_call(name, proto, witnesses))
    with (tmp / "src/cli/lua.rs").open("a") as f:
        f.write("\npub(super) fn abi_cli() {\n" + "\n".join(calls) + "\n}\n")
    root = tmp / "cli_probe.rs"
    root.write_text('\n'.join(['#[path = "src/cli/lua.rs"] mod cli;',
                               *(rust_witness(*args) for args in sorted(witnesses)),
                               'fn main() { cli::abi_cli(); }']))
    exe = tmp / "cli-probe"
    run([*rustc, "--edition=2024", "-Adead-code", "-Cpanic=abort", "--extern",
         f"rs_lua={tmp / 'librs_lua.rlib'}", "-C", f"link-arg={tmp / 'protect.o'}",
         "-o", exe, root])
    return [row.replace("signature\t", "cli\t", 1) for row in run([exe]).splitlines()]


def read_ir(path):
    """Only inspect external names. Non-default conventions must not match."""
    items = {}
    pattern = re.compile(r"^(define|declare) (.+?) @((?:lua|rs_)\w+)\((.*?)\) ")
    with path.open() as stream:
        for line in stream:
            m = pattern.match(line)
            if not m:
                continue
            args = []
            for raw in filter(None, m[4].split(", ")):
                # Ignore variable names and source pointer alignment hints,
                # but retain sign/zero-extension and ABI-affecting attributes.
                value = re.sub(r" %[^ ]+$| align \d+", "", raw)
                args.append(value)
            items[m[3]] = (m[1], Signature(m[2].removeprefix("dso_local "), tuple(args)))
    return items


def helper_types(path, names):
    """Read rustc's type metadata for each exact Rust-defined shim symbol.

    The IR symbol's !dbg attachment leads to a DISubprogram, a
    DISubroutineType and a tuple of return/argument types. Require the
    entire chain. An unsupported compiler format must not look like a pass.
    """
    definitions, metadata = {}, {}
    with path.open() as stream:
        for line in stream:
            if line.startswith("define "):
                m = re.search(r"@(rs_\w+)\(.*!dbg !(\d+)", line)
                if m and m[1] in names:
                    definitions[m[1]] = m[2]
            elif line.startswith("!") and " = " in line:
                key, value = line.rstrip().split(" = ", 1)
                if value.startswith(("!{", "!DI", "distinct !DISubprogram")) and not value.startswith("!DILocation"):
                    metadata[key[1:]] = value
    if names != definitions.keys():
        raise ValueError(f"missing rustc type metadata: {sorted(names - definitions.keys())}")
    rows = []
    for name, node in sorted(definitions.items()):
        try:
            signature = re.search(r"\btype: !(\d+)", metadata[node])[1]
            params = re.search(r"\btypes: !(\d+)", metadata[signature])[1]
            types = []
            for item in metadata[params].removeprefix("!{").removesuffix("}").split(", "):
                if item == "null":
                    types.append("()")
                else:
                    raw = re.search(r'\bname: "([^"]+)"', metadata[item.removeprefix("!")])[1]
                    types.append(raw.replace(r"\22", '"'))
        except (KeyError, TypeError) as exc:
            raise ValueError(f"cannot read rustc type metadata for {name}") from exc
        rows.append("\t".join(["signature", name, *types]))
    return rows


def lower(sig):
    """Lower the project's scalar and pointer-only C API to target IR carriers."""
    def carrier(ty):
        if ty.startswith(("*", "C(")):
            return "ptr"
        if ty.startswith("u"):
            return "i" + ty[1:]
        return {"f64": "double", "f32": "float", "bool": "i1 zeroext"}.get(ty, ty)

    return Signature(carrier(sig.result), tuple(map(carrier, sig.args)))


def prepare(root, tmp, reference, api, includes, tools, run):
    cc, cxx, rustc, nm, flags = tools
    active = run([*cc, "-std=c11", "-x", "c", "-I", reference, *flags, "-E", "-P", "-"], includes)
    checks = includes + assertions(api, [(m[2], m[0]) for m in CALLBACK.finditer(active)])
    unit = '#include "protect.c"\n#include "lauxlib.h"\n#include "lualib.h"\n'
    shim = tmp / "protect.o"
    scalar = tmp / "scalar"
    measurements = []
    for folder in (reference, root / "src/c_api/include"):
        base = ["-I", folder, *flags, "-Wall", "-Wextra", "-Werror"]
        c = [*cc, "-std=c11", "-x", "c", *base]
        cpp = [*cxx, "-std=c++17", "-x", "c++", *base]
        for compiler in (c, cpp):
            run([*compiler, "-", "-o", scalar], checks + SCALARS)
            measurements.append(dict(row.split("\t") for row in run([scalar]).splitlines()))
        # Every public C definition is compiled against both sets of headers.
        run([*c, "-I", root / "src/c_api/shim", "-Wstrict-prototypes", "-fPIC", "-O2",
             "-c", "-", "-o", shim], unit)
    scalars = measurements[0]
    if any(values != scalars for values in measurements):
        raise SystemExit(f"C and C++ ABI scalar types differ: {measurements}")
    preprocessed = run([*c, "-I", root / "src/c_api/shim", "-E", "-P", "-"], unit)
    public, callbacks, helpers = c_signatures(api, preprocessed, scalars)
    names = run([*nm, "-P", "-g", "--defined-only", shim])
    c_exports = set(re.findall(r"^(lua\w+) T\b", names, re.M))
    options = [*rustc, "--edition=2024", "--cfg", 'feature="c-api"', "-Cpanic=abort"]
    run([*options, "--crate-name", "rs_lua", "--crate-type", "rlib",
         "--emit=link,llvm-ir", "-Cdebuginfo=2", "--out-dir", tmp, root / "src/lib.rs"])
    run([*options, "--crate-name", "abi_cli", "--extern",
         f"rs_lua={tmp / 'librs_lua.rlib'}", "--emit=llvm-ir",
         "-o", tmp / "cli.ll", root / "src/cli/lua.rs"])
    lib = read_ir(tmp / "rs_lua.ll")
    cli = read_ir(tmp / "cli.ll")
    return public, callbacks, helpers, c_exports, lib, cli


def check(out, prepared, observations, pointer_bits, report):
    expected, callbacks, helpers, c_exports, lib, cli = prepared
    failures, functions, callback_types, cli_types_ = [], {}, {}, {}
    imports = callback_imports(prepared)
    for row in observations:
        category, name, *values = row.split("\t")
        types = [rust_type(v, pointer_bits) for v in values]
        if category == "callback":
            callback_types[name], = types
        else:
            args = types[1:]
            ir, output = (cli, cli_types_) if category == "cli" else (lib, functions)
            if name in ir and ir[name][1].args[-1:] == ("...",):
                args.append("...")
            if name in output:
                raise ValueError(f"duplicate function probe: {name}")
            output[name] = Signature(types[0], tuple(args))

    rows = []
    for name, prototype in sorted(callbacks.items()):
        actual = callback_types.get(name, "")
        if name == "lua_Writer" and not actual:
            status = "C-shim-only"
        elif actual == "C" + str(prototype):
            status = "checked"
        else:
            status = "mismatch"
            failures.append(name)
        rows.append([name, prototype, actual, status])
    report(out / "callbacks.csv", "name c_type rust_type status", rows)

    def verify(name, role, prototype, requires_ir):
        actual = lib.get(name)
        caller = cli.get(name)
        abi = lower(prototype)
        if actual and actual != (role, abi):
            return False
        if caller:
            # The standalone interpreter uses an opaque void pointer in
            # every state position, including its C continuation type.
            actual_cli = cli_types_.get(name)
            opaque = str(prototype).replace("*mut lua_State", "*mut void")
            if caller != ("declare", abi) or str(actual_cli) not in (str(prototype), opaque):
                return False
        return not requires_ir or actual is not None or (role == "declare" and caller is not None)

    rows = []
    for name, prototype in sorted(expected.items()):
        native = name not in c_exports
        valid = verify(name, "define" if native else "declare", prototype, native)
        if native:
            valid &= functions.get(name) == prototype
        if not valid:
            failures.append(name)
        rows.append([name, "Rust" if native else "C shim", prototype,
                     functions.get(name, ""), lib.get(name, ("", ""))[1],
                     cli_types_.get(name, ""), cli.get(name, ("", ""))[1], "checked" if valid else "mismatch"])
    report(out / "signatures.csv", "name owner reference rust_type rust_ir cli_type cli_ir status", rows)
    print(f"{len(rows)} C11/C++17 prototypes, {len(functions.keys() & expected.keys())} Rust extern C definitions, "
          f"{len(c_exports)} C shim definitions, {len(callbacks)} callback typedefs.")
    rows = []
    names = helpers.keys() | {n for n in lib.keys() | cli.keys() if n.startswith("rs_")}
    for name in sorted(names):
        role, prototype = helpers.get(name, ("", None))
        valid = prototype and verify(name, role, prototype, True)
        if name in imports:
            status = "extern-lint-and-IR"
        elif name in functions:
            status = "type-and-IR"
            if prototype and functions[name] != prototype:
                # The four invoke/read guards take an opaque first state
                # pointer. No other parameter or callback is erased.
                if (role == "declare" and prototype.args[:1] == ("*mut lua_State",)
                        and functions[name] == Signature(prototype.result, ("*mut void", *prototype.args[1:]))):
                    status = "opaque-state-and-IR"
                else:
                    valid = False
        elif name in cli_types_ and name not in lib:
            status = "CLI-type-and-IR"
        else:
            # IR widths alone would miss same-width signedness mistakes.
            valid = False
        if not valid:
            failures.append(name)
            status = "mismatch"
        rows.append([name, role, prototype, functions.get(name, ""), lower(prototype) if prototype else "",
                     lib.get(name, ("", ""))[1], cli_types_.get(name, ""), cli.get(name, ("", ""))[1], status])
    report(out / "bridge.csv", "name rust_role c_type rust_type c_lowered rust_ir cli_type cli_ir status", rows)
    print(f"{len(rows)} internal shim call shapes, {len(functions.keys() & names)} Rust type probes, "
          f"{len(imports)} extern lint checks, {len(cli_types_)} CLI imports, {len(failures)} errors.")
    return failures

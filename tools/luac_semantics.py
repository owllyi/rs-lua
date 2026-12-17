"""Bounded, compile-only semantic differentials against Lua 5.5.1.

Use the same source, listing and cross-load checks as luac_bounds. Each
generated statement has an independent function and a fresh constant pool.
No Lua source files are read and no chunk is executed.
"""
from contextlib import redirect_stdout
from io import StringIO
from itertools import islice, product
from pathlib import Path
import sys
import tempfile

from luac_bounds import Case, compare


def arithmetic():
    terms = ("0", "0.0", "1", "-1", "2.5", "-128", "128", "65536.0", "0x1p-1074",
             "0x1p63", "0x7fffffffffffffff", "1e309", "a", "t.x", "f()")
    for x, op, y in product(terms, "+ - * / // % ^ & | ~ << >>".split(), terms):
        yield f"return {x} {op} {y}"


def comparisons():
    # A float can set C even when a pending jump or the immediate range
    # prevents using it as an immediate. The listing omits some C fields.
    left = ("1", "1.0", "128", "-127", "129", "65536.0", "a", "a+b", "t.x", "a and b")
    right = ("1", "1.0", "1.5", "129.0", "65536.0", "0x1p63", "0x7fffffffffffffff",
             "a", "t.x", "f()", "c and 1.0", "c or 65536.0", "c and 0.5", "c or 1")
    for x, op, y in product(left, ("<", "<=", ">", ">=", "==", "~="), right):
        yield f"return ({x}) {op} ({y})"


def short_circuit():
    terms = ("nil", "false", "true", "1", "0.0", "a", "t.x", "not b", "a<b", "f()",
             "(a or b)", "(c and t.x)", "(a==b or t.x)", "(a and 1.0)", "...")
    for x, op, y in product(terms, ("and", "or"), terms):
        text = f"{x}\n{op}\n{y}"
        yield f"return {text}"
        yield f"if not (\n{text}\n) then return 1 end"
        yield f"return t[\n{text}\n]"
        yield f"t.x = ({text}) or c"


def declarations():
    for val in ("nil", "false", "true", "1", "1.0", '"k"', "1+2", "true and 1", "a", "{}"):
        pre = f"local x<const> = {val}\n"
        for expr in ("x", "(x)", "x+1", "not x", "true and x", "a and x", "x or a"):
            yield pre + f"t.a = {expr}"
            yield pre + f"return {{[x]={expr}}}"
            yield pre + f"if {expr} then return 1 end"
        yield pre + "local y<const> = x;return function()t.x=y end"
        yield pre + "t.x,t.y=x,x"
    for env, name in product(("nil", '"env"', "1", "t"), ("g", "g" * 40, "g" * 41)):
        pre = f"local _ENV<const> = {env}\n"
        yield pre + f"return {name}"
        yield pre + f"global {name}=1"
        yield pre + f"global {name},w=1,2"
        yield pre + f"global w,{name}=f()"
        yield pre + f"global function {name}()return {name} end"
        yield pre + f"return function()return {name} end"
    for intro in ("global x", "global x<const>", "global *", "global <const> *"):
        for shadow in ("local x=1", "local x<const> = 2", "global x", "global *"):
            yield f"{intro}\ndo {shadow}\nreturn function() return x end end"


def closures():
    for obj, key in product(("x", "(x)", "(true and x)", "(a and x)", "x.k", "(x.k)"),
                            ("a", "x", "x.y", "x[f()]", "t.x", "(t).x", "not a", "not x.y",
                             "a == x", "a and x", "f()", "(...)", "...", "1", '"k"')):
        pre = "local x\nreturn function(a,f,...)\n"
        yield pre + f"return {obj}[\n{key}\n] end"
        yield pre + f"{obj}[{key}]=a end"
    for obj, key in product(("args", "(args)", "(true and args)", "(false or args)", "(a or args)"),
                            (".k", "[1]", '["k"]', "[t.x]", "[args[1]]", "[f()]", "[...]")):
        pre = "return function(a,f,...args) "
        yield pre + f"return {obj}{key},args end"
        yield pre + f"{obj}{key}=a end"
        yield pre + f"return {obj}{key} and args[1] end"
    for param, suffix in product(("args", "_ENV"), (".k", ":m", ".k:m", "." + "k" * 41)):
        yield f"return function(...{param}) function {param}{suffix}() return a end end"


def jumps():
    # The last label in the function exits the parameter scope. A label
    # followed by a return does not. Test both with identical inner code.
    declarations = ("", "local x=1", "local x<close> = nil", "local x<const> = 1",
                    "local function cap()return a end", "local x;local function cap()return x end",
                    "global *", "global x", "local x<close>,y<const> = nil,1")
    blocks = ("do %s end", "if a then %s end", "for i=1,2 do %s end",
              "for i,j in function()end do %s end", "repeat %s until true", "while false do %s end")
    for intro, block, branch in product(declarations, blocks, ("goto L", "if a then goto L end")):
        body = intro + "\n" + branch
        yield (block % body) + "\n::L::"
        yield (block % body) + "\n::L:: return a"
        yield block % (body + "\n::L::")
        if block.startswith(("for", "repeat", "while")):
            yield block % (intro + "\nif a then break end")
    for intro in declarations:
        yield intro + "\ngoto L\n::L::"
        yield intro + "\nif false then goto L end\n::L:: ::M::"


def separators():
    for expr in ("a", "t.x", "x", "a or b", "a == b", "not a", "(t.x)", "(x)", "f()", "..."):
        yield f"return {expr}\n, a"
        yield f"return f({expr}\n,\na)"
        yield f"local z,w = {expr}\n,\na"
        yield f"global z,w = {expr}\n,\na"
        yield f"a,b = {expr}\n,a"
        yield f"for k in {expr}\n,a do break end"
        yield f"return {{[\n{expr}\n]=1}}"
        yield f"return (\n{expr}\n)\n+ 1"


def method_lines():
    for gap in ("\n", " -- comment\n", "\n\n"):
        for root in ("x", "t.x", "t.k.x"):
            yield f"function {root}{gap}.m()return 1 end"
            yield f"function {root}{gap}:m()return self end"
            yield f"return {root}:{gap}m()"
        yield f"return function{gap}(a,...)return a,... end"
        yield f"global{gap}function x()return x end"
        yield f"global{gap}()"
        yield f"global{gap}.k=1"
        for name, tail in product(("x", "f", "global"), ("()", ".k", "[1]", "{}", '\"s\"', "=1")):
            yield "return {" + name + gap + tail + "}"


def errors():
    yield "global x; return y", "variable 'y' not declared"
    yield "global _ENV,x; return x", "_ENV is global"
    for decl in ("global <close> x", "global x<close>"):
        yield decl, "global variables cannot be to-be-closed"
    for decl in ("local <close> a,b", "local a<close>,b<close> = nil,nil"):
        yield decl, "multiple to-be-closed variables"
    for decl in ("local x<const> = 1", "local x<close> = nil", "global x<const>", "global <const> *"):
        yield decl + "\nx=2", "attempt to assign to const variable 'x'"
        yield decl + "\nreturn function() x=2 end", "attempt to assign to const variable 'x'"
    for decl in ("local y", "local y<const> = 1", "local y<close> = nil", "global y", "global *"):
        yield f"goto L\n{decl}\n::L::\nreturn 1", "jumps into the scope"
    yield "repeat goto L\nlocal y\n::L:: until true", "jumps into the scope"
    yield "::L::\ndo ::L:: end", "label 'L' already defined"
    yield "goto missing", "no visible label 'missing'"


def pack(statements):
    return "\n".join("do local function probe(a,b,c,d,f,t,...)\n" + s + "\nend end"
                     for s in statements).encode()


def verify(case, compilers, root):
    if len(case.src) > 64 * 1024:
        raise SystemExit(f"{case.name} exceeds the 64 KiB source limit")
    # compare prints per-chunk success lines. Report one total per group.
    with redirect_stdout(StringIO()):
        return compare(case, compilers, root)


def run(compilers, root):
    pairs = batches = total = 0
    for group in (arithmetic, comparisons, short_circuit, declarations, closures, jumps, separators,
                  method_lines):
        statements = iter(dict.fromkeys(group()))
        n = 0
        while batch := list(islice(statements, 64)):
            name = f"{group.__name__}[{n}:{n + len(batch)}]"
            try:
                pairs += verify(Case(name, pack(batch)), compilers, root)
            except SystemExit:
                # Isolate a mismatch to one tiny source if it also fails alone.
                for i, text in enumerate(batch, n):
                    try:
                        verify(Case(f"{group.__name__}[{i}]", pack([text])), compilers, root)
                    except SystemExit as exc:
                        raise SystemExit(f"{exc}\n{pack([text]).decode()}") from exc
                raise
            batches += 1
            n += len(batch)
        print(f"{group.__name__}: {n} generated functions")
        total += n
    rejected = 0
    for text, error in errors():
        pairs += verify(Case(f"diagnostic-{rejected}", text.encode(), error=error.encode()),
                        compilers, root)
        rejected += 1
    print(f"{total} functions in {batches} chunks, {rejected} expected failures, {pairs} luac pairs. "
          "Full and stripped dumps, listings, cross-loads and diagnostics matched. No chunks executed.")


if __name__ == "__main__":
    if len(sys.argv) not in (2, 3):
        raise SystemExit("usage: luac_semantics.py LUA_SRC [RUST_LUAC]")
    reference = Path(sys.argv[1]).resolve() / "luac"
    rust = Path(sys.argv[2] if len(sys.argv) > 2 else "target/release/luac").resolve()
    with tempfile.TemporaryDirectory(dir="target") as tmp:
        run((reference, rust), Path(tmp).resolve())

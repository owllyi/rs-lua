"""Byte-exact standalone Lua CLI edge cases with isolated inputs and no PTY.

Usage: python3 tools/cli_edges.py /path/to/lua-5.5.1/src target/release/lua
The C interpreter never receives a negative or overflowing argument count.
"""
from collections import Counter
import os
from pathlib import Path
import subprocess
import sys
import tempfile


# A lua_Integer converted to int outside its range is implementation-defined.
# Require this host's actual C11 result to be a small, non-negative count
# *before* passing any of these values to lua.c:pushargs.
NARROW = r"""
#include <limits.h>
#include <stdio.h>
#include "lua.h"

int main(void) {
    _Static_assert(INT_MAX == 2147483647, "expected a 32-bit C int");
    _Static_assert(sizeof(lua_Integer) == 8, "expected 64-bit lua_Integer");
    const lua_Integer values[] = {
        4294967296LL, 4294967297LL, 8589934594LL, 1152921504606846979LL,
        -4294967296LL, -4294967295LL, -8589934590LL, LUA_MININTEGER
    };
    for (size_t i = 0; i < sizeof(values) / sizeof(*values); i++) {
        int n = (int)values[i];
        if (n < 0 || n > 3) return 1;
        printf("%lld %d\n", (long long)values[i], n);
    }
    return 0;
}
"""


def counts(src, cwd):
    exe = cwd / "probe"
    subprocess.run(["cc", "-std=c11", "-pedantic-errors", "-Wall", "-Wextra", "-Werror",
                    "-I", src, "-x", "c", "-", "-o", exe], input=NARROW.encode(), cwd=cwd,
                   env={**os.environ, "TMPDIR": str(cwd)}, check=True)
    rows = subprocess.check_output([exe], cwd=cwd, env={"LC_ALL": "C"}).splitlines()
    return [(int(value), int(n)) for value, n in (row.split() for row in rows)]


def check(src, rust, cwd):
    default = {"LC_ALL": "C", "HOME": ".", "TERM": "dumb", "INPUTRC": "./missing",
               "LUA_PATH": "./?.lua", "LUA_CPATH": "", "LUA_READLINELIB": "./no-editor.so"}
    total, failed = Counter(), Counter()

    def run(exe, args, data, env, name):
        p = subprocess.run([name, *args], executable=exe, cwd=cwd, env={**default, **env},
                           input=data, capture_output=True, timeout=10)
        return p.returncode, p.stdout, p.stderr

    def pair(group, *args, status=0, data=b"", env=None, name="lua", expected=None):
        total[group] += 1
        c, rs = (run(exe, args, data, env or {}, name) for exe in (src / "lua", rust))
        if c != rs or c[0] != status or (expected is not None and c[1] != expected):
            failed[group] += 1
            print(f"{group} #{total[group]} argv={args!r} env={env!r} in={data[:80]!r}"
                  f"\nC    {c!r}\nRust {rs!r}\nexpected status {status}, stdout {expected!r}")

    def length(expr):
        return ("arg=setmetatable({'A','B','C'}, {__len=function()return " + expr +
                " end,__index=function()error('raw access expected')end})")

    data = b"print(select('#',...), ...)"
    for value, n in counts(src, cwd):
        # Lua parses the decimal spelling of -2^63 as a float. Check the
        # integer value from math.mininteger as well.
        expr = "math.mininteger" if value == -(1 << 63) else str(value)
        out = b"\t".join([str(n).encode(), *[b"A", b"B", b"C"][:n]]) + b"\n"
        pair("narrow", "-e", length(expr), "-", data=data, expected=out)
        pair("narrow", "-e", length(repr(str(value))), "-", data=data, expected=out)

    for expr in ("0", "1", "2.0", "3", "4", "' 2 '", "'0x3'", "0, 2", "2, 0"):
        pair("arg", "-e", length(expr), "-", data=data)
    for expr in ("", "nil", "false", "{}", "function()end", "1.5", "'2.1'", "'nan'",
                 "error('invalid length')", "error(false)", "error(123)", "1000000"):
        pair("arg", "-e", length(expr), "-", data=data, status=1)
    for body in ("t[1]='new'; return 1", "arg={1,2,3};return 1", "arg=nil;return 2",
                 "t[2]=nil;return 3", "return #t[1]"):
        code = "arg=setmetatable({'ab',2,3},{__len=function(t)" + body + " end})"
        pair("arg", "-e", code, "-", data=data)
    pair("arg", "-e", "arg=nil;setmetatable(_G,{__index=function(_,k)if k=='arg' then "
         "return {'replaced'} end end})", "-", data=data)
    pair("arg", "-e", "arg=nil;setmetatable(_G,{__index=function()error('lookup')end})",
         "-", data=data, status=1)

    # lua.c does n+3 and passes n to lua_pcall. Do not feed it negative
    # counts (function slot at/above top) or signed overflow. Check only the
    # Rust safety guard here, separately from the official comparison.
    guards = ("-1", "-2", "-2147483648", "2147483645", "2147483646", "2147483647",
              "4294967295", "math.maxinteger")
    for expr in guards:
        result = run(rust, ["-e", length(expr), "-"], data, {}, "lua")
        if result != (1, b"", b"lua: stack overflow (too many arguments to script)\n"):
            raise SystemExit(f"Rust-only guard {expr}: {result!r}")

    (cwd / "-").write_bytes(b"print('init from dash',arg[0])")
    (cwd / "@init").write_bytes(b"print('init from at',arg[0])")
    (cwd / "launch.lua").write_bytes(b"\xef\xbb\xbf#!lua\nprint('init',arg[0])")
    (cwd / "script.lua").write_bytes(b"print('script',arg[-1],arg[0],...)")
    for value, status in (("@-", 0), ("@@init", 0), ("@launch.lua", 0), ("@", 1),
                          ("@./absent", 1), ("local =", 1), ("error('in init',0)", 1),
                          ("print(arg[-1],arg[0]);arg[1]='changed'", 0), ("", 0)):
        pair("env", "-e", "print('eval')", "script.lua", "orig", status=status,
             env={"LUA_INIT": "error('fallback')", "LUA_INIT_5_5": value})
    pair("env", "-E", "-W", "-e", "print(debug.getregistry().LUA_NOENV,package.path,"
         "package.cpath)", env={"LUA_INIT": "error(1)", "LUA_INIT_5_5": "@absent",
                                "LUA_PATH_5_5": "a", "LUA_CPATH_5_5": "b"})
    for path in ("", ";;;", ";;;;", "a;;b;;c", ";;a;;", " ; ; ", "x;;;y;z"):
        pair("env", "-e", "print(package.path,package.cpath,debug.getregistry().LUA_NOENV)",
             env={"LUA_PATH_5_5": path, "LUA_CPATH_5_5": path})
    pair("env", "-e", "warn('off')", "-W", "-e", "warn('on')",
         env={"LUA_INIT": "warn('@on');warn('init')"})
    pair("env", "-W", "-e", "warn('on')", env={"LUA_INIT_5_5": "warn('before')"})

    require = "require=function(name) print('name',name); return 'value',1 end"
    for spec in ("a=", "=x", "a=b=c", "a-2=renamed", "a-v1-2", "t.x", ""):
        key = spec.split("=")[0] if "=" in spec else spec.split("-")[0]
        pair("module", "-e", require, "-l", spec, "-e", "print(_G[" + repr(key) + "],arg[4])")
    for setup in ("require=nil", "require=false", "require=function()error('module')end",
                  "require=nil;setmetatable(_G,{__index=function()error('lookup')end})",
                  require + ";setmetatable(_G,{__newindex=function()error('write')end})"):
        pair("module", "-e", setup, "-l", "new=absent", status=1)

    # On the slow field path the C API anchors the string key on top.
    pair("api-frame", "-e", "require=nil; setmetatable(_G,{__index=function(_,k)"
         "print(debug.getlocal(2,3)); return function()end end})", "-l", "abc")
    pair("api-frame", "-e", require + ";setmetatable(_G,{__newindex=function(_,k,v)"
         "print(debug.getlocal(2,3));print(debug.getlocal(2,4)) end})", "-l", "my=abc")
    pair("api-frame", "-e", "arg=nil; setmetatable(_G,{__index=function(_,k)"
         "print(debug.getlocal(2,4));return {'new'} end})", "-", data=data)
    pair("api-frame", "-i", "-e", "setmetatable(_G,{__index=function(_,k)"
         "print(debug.getlocal(2,1)) end})", data=b"5\n")
    pair("api-frame", "-i", "-e", "local out=print; print=nil; _PROMPT='first:';"
         "setmetatable(_G,{__index=function(_,k)out(debug.getlocal(2,2));return out end})",
         data=b"5\n")

    for name in ("", "./embedded lua", b"lua\xff"):
        for args in (("-Z",), ("-e", "error('diagnostic')"), ("missing script.lua",)):
            pair("diagnostic", *args, name=name, status=1)
    for args in ((b"-ebad='\xff",), (b"-e", b"'\xff'"), (b"missing\xfe.lua",),
                 ("-e", "error('first\\0second',0)"), ("-e", "error(setmetatable({},"
                  "{__tostring=function()return 'first\\0second' end}),0)")):
        pair("diagnostic", *args, status=1)

    # Only finite foreground streams. Force the fgets path without a PTY.
    for slot in (1, 2, 3):
        body = ("local n,x=debug.getlocal(2," + str(slot) + ");"
                "return tostring(n)..':'..(type(x)=='string' and x or type(x))..'|'")
        for init in ("_PROMPT2=setmetatable({},{__tostring=function()" + body + " end})",
                     "setmetatable(_G,{__index=function(_,k)if k=='_PROMPT2' then " +
                     body + " end end})"):
            pair("repl-frame", "-i", "-e", init, data=b"v=\n1+\n2\nv\n")
    pair("repl-frame", "-i", "-e", "_PROMPT2=setmetatable({},{__tostring=function()"
         "debug.setlocal(2,1,'v=9+');return 'next:' end})", data=b"v=\n2\nv\n")
    pair("repl-frame", "-i", "-e", "_PROMPT2=setmetatable({},{__tostring=function()"
         "local _,x=debug.getlocal(2,2);return type(x)..'|' end})", data=b"v=\n")
    for n in (509, 510, 511, 512, 513, 1022):
        pair("repl", "-i", data=b"--" + b"x" * (n - 2) + b"\n7\n")
    for stream in (b"stmt=\n3+\n4\nstmt\n", b"if true then\nprint('then')\nend\n",
                   b"local\tf=1\nf\n", b"local\n", b"1+2\0junk\n5\n",
                   b"bad=\n)\n123\n", b"error('first')\n7\nerror('second')\n8\n",
                   b"io.read(1)\n3\n4\n", b"-- comment\r\nx=\r\n2\r\nx\r\n"):
        pair("repl", "-i", "-e", "_PROMPT='first:';_PROMPT2='next:'", data=stream)
    for key in ("_PROMPT", "_PROMPT2"):
        for stmt in ("error('prompt error')", "error(false)", "return nil"):
            init = f"{key}=setmetatable({{}},{{__tostring=function(){stmt} end}})"
            pair("repl", "-i", "-e", init, data=b"v=\n2\n", status=1)
    pair("repl", "-W", "-i", "-e", "setmetatable(_G,{__index=function(_,k)if "
         "k=='_PROMPT2' then error('second prompt') end end})", data=b"x=\n", status=1)
    pair("repl", "-i", "-e", "print=nil;setmetatable(_G,{__index=function()"
         "error('print lookup')end});_PROMPT='>'", data=b"1\n", status=1)

    for group, size in total.items():
        print(f"{group}: {size - failed[group]}/{size}")
    print(f"{sum(total.values())-sum(failed.values())}/{sum(total.values())} "
          f"matched exit status, stdout and stderr. {len(guards)} Rust-only guards passed.")
    if failed:
        raise SystemExit(1)


if __name__ == "__main__":
    src = Path(sys.argv[1]).resolve()
    rust = Path(sys.argv[2] if len(sys.argv) > 2 else "target/debug/lua").resolve()
    with tempfile.TemporaryDirectory(dir="target") as folder:
        check(src, rust, Path(folder).resolve())

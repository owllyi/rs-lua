"""Run only these local CLI examples, separately under each interpreter."""
from pathlib import Path
import subprocess
import sys
import tempfile


def check(src, rust, cwd):
    exact = 0

    def pair(*args, stdin=b"", status=0, env=None):
        nonlocal exact
        # The same argv[0] appears both in diagnostics and in the arg table.
        commands = [src / "lua", rust]
        results = [subprocess.run(["lua", *args], executable=exe, cwd=cwd, input=stdin,
                                  env={"LC_ALL": "C", **(env or {})}, capture_output=True, timeout=10)
                   for exe in commands]
        c, rs = results
        if c.returncode != status or rs.returncode != status:
            raise SystemExit(f"{args!r}: expected exit {status}, got {c.returncode} and {rs.returncode}"
                             f"\nC {c.stderr!r}\nRust {rs.stderr!r}")
        if c.stdout != rs.stdout:
            raise SystemExit(f"{args!r} stdout\nC {c.stdout!r}\nRust {rs.stdout!r}")
        if c.stderr != rs.stderr:
            raise SystemExit(f"{args!r} stderr\nC {c.stderr!r}\nRust {rs.stderr!r}")
        exact += 1

    (cwd / "args.lua").write_bytes(b"print(arg[-2],arg[-1],arg[0],#arg,...)\n")
    (cwd / "-").write_bytes(b'print("file",arg[0],...)\n')
    (cwd / "init.lua").write_bytes(b"frominit = 42\n")
    (cwd / "bom.lua").write_bytes(b"\xef\xbb\xbf#!lua\nprint('file', ...)\n")
    (cwd / "failed.lua").write_bytes(b"#!lua\nlocal =\n")
    subprocess.run([src / "luac", "-s", "-o", "args.bin", "args.lua"], cwd=cwd, check=True)

    pair("-v")
    pair("-v", "-v", "-E")
    pair("-e", "print('ok',42,true,false,nil)")
    pair("-ex=20", "-e", "print(x+22)")
    pair("-v", "-e", "print(arg[0],arg[1],arg[2],arg[3],#arg)")
    pair("-E", "-e", "print(math.max(-3,9),utf8.len('中文'))")
    pair("-e", "function require(n) return n end", "-lm=foo", "-l", "bar-1",
         "-e", "print(m, bar)")
    pair("-W", "-e", "warn('on')")
    pair("-e", "warn('off')")
    pair("-e", "warn('quiet')", "-W", "-e", "warn('enabled')")
    pair("-e", "warn('quiet')", env={"LUA_INIT": "warn('init')"})
    pair("-e", "print(frominit)", env={"LUA_INIT": "frominit=21"})
    pair("-E", "-e", "print(frominit)", env={"LUA_INIT": "frominit=21"})
    pair("-e", "print(frominit)", env={"LUA_INIT": "frominit=21", "LUA_INIT_5_5": "frominit=99"})
    pair("-e", "print(frominit)", env={"LUA_INIT_5_5": "@init.lua"})
    pair("-E", "args.lua", "-e", "--", "hi there")
    pair("args.lua")
    pair("-e", "arg[1]='new';arg[2]='extra'", "args.lua", "old")
    pair("-e", "arg={'x','y'}", "args.lua", "ignored")
    pair("args.lua", *map(str, range(256)))
    pair("--", "-", "argument", stdin=b"print('stdin')")
    pair("bom.lua", "-v", "abc")
    pair("args.bin", "one", "two")
    pair("-", "one", "two", stdin=(cwd / "args.bin").read_bytes())
    pair(stdin=b"print('default',arg[0])")
    pair("-E", stdin=b"\xef\xbb\xbf#comment\nprint('implicit',arg[1])")
    pair("-", "-v", stdin=b"print('explicit', arg[0], ...)")
    pair("-e", "print('once')", stdin=b"print('twice')")
    pair("-i", stdin=b"2+3\nx=12\nx\n")
    pair("-i", "-e", "x=11", stdin=b"if x then\nprint(x)\nend\n")
    for args in (("-e",), ("-l",), ("-e", "-E"), ("-vX",), ("--bad",),
                 ("-e", "local ="), ("missing.lua",), ("failed.lua",),
                 ("-e", "arg=nil", "args.lua")):
        pair(*args, status=1)
    pair("-e", "print(1)", env={"LUA_INIT": "local ="}, status=1)
    pair("-", stdin=b"local =", status=1)
    # Lua 5.5.1's implicit stdin path reports errors but exits successfully.
    pair(stdin=b"local =")
    for code in ("local a; a()", "error('example')"):
        pair("-e", code, status=1)

    # Keep all loaded chunks within this temporary directory. No official
    # scripts, external modules or inherited initialization code are run.
    (cwd / "runtime.lua").write_bytes(b"local x\nx()\n")
    (cwd / "mod-v3.lua").write_bytes(b"return {x=arg[1]}\n")
    (cwd / "moderr.lua").write_bytes(b"error('loaded')\n")
    (cwd / "first.lua").write_bytes(b"print('first',arg[1]); number=12;return {value=number*3}")
    (cwd / "second.lua").write_bytes(b"print(number,first.value,arg[0])")
    (cwd / "shebang.bin").write_bytes(b"# comment\n" + (cwd / "args.bin").read_bytes())
    pair("shebang.bin", "arg")
    pair("runtime.lua", status=1)
    for source in (b"", b"\xef\xbb\xbf", b"\xef\xbb\xbfprint(3)", b"# comment without newline"):
        (cwd / "temp.lua").write_bytes(source)
        pair("temp.lua")
    for prefix in (b"\xef", b"\xef\xbb"):
        for body in (b"", b"print(3)"):
            (cwd / "temp.lua").write_bytes(prefix + body)
            pair("temp.lua", status=1)

    pair("-", "--", stdin=b"print(\n1,a\n)\n")
    pair("-", "-h", stdin=b"print(arg[1])")
    pair("-e ", "--", "args.lua", "a", "b", "c")
    pair("-e", "arg[1]=100", "-", stdin=b"print(...)")
    pair("-e", "arg=1", "-", status=1)
    pair("-e", "arg={[1]='a',[3]='c'}", "-", stdin=b"print(...)")
    pair("-e", "arg=setmetatable({},{__len=function()return 3 end,"
         "__index=function(t,k)return k*2 end})", "-", stdin=b"print(...)")
    for body in ("return 1.2", "error('x')", "error({})"):
        pair("-e", f"arg=setmetatable({{}},{{__len=function(){body} end}})", "-", status=1)
    for args in (("-h",), ("---",), ("-Ex", "--"), ("-vv",), ("-iv",),
                 ("--", "-i"), ("-e", "--"), ("-l", "-v"), (b"-\xff",)):
        pair(*args, status=1)
    pair("--")
    pair("-W")
    for code in ("a", "a.b", "a+a", "local a<const> = 3; a", "f()=2"):
        pair("-e", code, status=1)

    for init in ("error('init')", "@runtime.lua", "error({})", "@absent.lua"):
        pair("-e", "print('after')", env={"LUA_INIT": init}, status=1)
    pair("-e", "print('again')", env={"LUA_INIT": "@first.lua"})
    pair("first.lua", "xx", env={"LUA_INIT": "@first.lua"})
    pair("first.lua", "xx", env={"LUA_INIT": "@first.lua", "LUA_INIT_5_5": ""})
    for path in (";", ";;", "a;;b", ";;b", "a;;", "a;b;;c"):
        pair("-e", "print(package.path)", env={"LUA_PATH": path})
    pair("-e", "print(package.path,package.cpath)",
         env={"LUA_PATH": "p", "LUA_CPATH": "c", "LUA_PATH_5_5": "p5", "LUA_CPATH_5_5": "c5"})
    pair("-E", "-e", "print(package.path,package.cpath)",
         env={"LUA_PATH": "p", "LUA_CPATH": "c", "LUA_INIT": "error(1)"})
    path = {"LUA_PATH": "./?.lua", "LUA_CPATH": "./?.so"}
    pair("-l", "str=string", "-lm=math", "-e", "print(str.upper'hi',m.max(9,10))")
    pair("-lmod-v3", "-e", "print(mod.x)", env=path)
    pair("-l", "x-v1=mod-v3", "-e", "print(_G['x-v1'].x)", env=path)
    pair("-l", "moderr", env=path, status=1)
    pair("-l", "absent", env={"LUA_PATH": "./?.lua", "LUA_CPATH": ""}, status=1)
    pair("-l", "first", "-lsecond", "-lstring", "-l", "io", "second.lua", "x", env=path)
    pair("-W", "-e", "warn('@allow'); warn('@off','x','@off'); warn('@off'); "
         "warn('@on','y','@on'); warn('@on'); warn('','@on'); warn('Z','Z','Z')")

    # Finalizers have a separate error channel and run in reverse order.
    pair("-W", "-e", "u=setmetatable({}, {__gc=function()error('gc') end})")
    pair("-W", "-e", "a=setmetatable({},{__gc=function()error('first')end});"
         "b=setmetatable({},{__gc=function()error('second')end})")
    pair("-W", "-e", "collectgarbage('stop'); setmetatable({},{__gc=function()print(1)end});"
         "setmetatable({},{__gc=function() print(2); setmetatable({},{__gc=function()print(3)end});"
         "print(collectgarbage() or false) end})")
    pair("-e", "local f <close> = setmetatable({},{__close=function()print('first')end});"
         "local g <close> = setmetatable({},{__close=function()print('second')end})")
    pair("-e", "local f=assert(io.open('user.tmp','w')); f:write('abc'); f=nil; collectgarbage();"
         "local r=assert(io.open('user.tmp','r')); print(#r:read('a')); r:close()")

    # The runtime handler must examine live frames. A successful __tostring
    # returns the entire error text. Other errors carry their own tracebacks.
    for code in (
        "error('example',0)", "error(nil)", "error(false)", "error()", "error(42)",
        "error(1.0)", "error(1.2345)", "error(math.maxinteger)", "error({})",
        "error(function()end)", r"error('left\0right')", r"error('\255\254')",
        "error(setmetatable({}, {__name='Custom'}))",
        "error(setmetatable({}, {__tostring=function()return 'hello'end}))",
        "error(setmetatable({}, {__tostring=function()return 42 end}))",
        "error(setmetatable({}, {__tostring=function()return false end}))",
        "error(setmetatable({}, {__tostring=function()error('nested')end}))",
        r"error(setmetatable({}, {__tostring=function()return 'abc\0def' end}))",
        "local t={offset=10}\nsetmetatable(t,{__tostring=function(x)\n"
        "return tostring(debug.getinfo(4).currentline+x.offset)\nend})\nerror(t)",
        "local function f() error('inside') end\nf()",
        "local function f() error('inside') end\nlocal function g() f() end\ng()",
        "local function f(n) if n==0 then error('x') end; f(n-1) end; f(40)",
        "local function f(n) if n==0 then error('x') end; return f(n-1) end; f(40)",
        "local t={};function t:f()error('method')end;t:f()",
        "local t={};function t.f()error('field')end;t.f()",
        "local t=setmetatable({},{__index=function()error('index')end}); print(t.a)",
        "local t=setmetatable({},{__call=function()error('call')end});t()",
        "assert(false,'assertion')", "assert(false)", "local a; return a.b",
        "local a;return #a", "return 1//0", "return 1%0", "local a;print(a+1)",
        "local a;print(a..'!')", "do local x=1; x() end", "local t={} t:unknown()",
        "return load(\"error('test')\")()", "local ok,f=pcall(error,false);error(f)",
        "local f=assert(load('local x;return x()','=demo'));return f()",
        "local a={} print(a.b.c)", "print((false).x)", "io.open()",
        "local s='x'; print(s+5)", "string.byte()", "math.abs()",
        "local fn=math.abs;fn(nil)", "local t={x=math.abs};t:x()",
    ):
        pair("-e", code, status=1)
    for code in (
        "print(debug.traceback('tb'))", "print(debug.getinfo(2).what)",
        "print(debug.getinfo(3))", "print(debug.getinfo(2).nups)",
        "print(debug.getlocal(2,1))", "print(type(select(2,debug.getlocal(2,2))))",
        "print(debug.getinfo(1,'S').short_src)",
        "local ok,why=pcall(function() error('inner') end);print(ok,why)",
        "local ok,why=xpcall(function()error('inner')end,debug.traceback);print(ok,why)",
        "local co=coroutine.create(function()error('x')end);print(coroutine.resume(co))",
        "print(pcall(math.abs,{}))", "print(pcall(string.byte,{}))", "print(pcall(string.rep,''))",
        "print(pcall(warn))", "print(pcall(warn,'bad',{}))", "io.write('left');print('right')",
        "print('foo');io.write('bar');print(1,2,'3')",
        "io.write('left');print(io.write('right')==io.stdout)",
    ):
        pair("-e", code)
    for stdin in (b"local v;v()", b"error('from stdin')", b"error({})"):
        pair(stdin=stdin)
        pair("-", stdin=stdin, status=1)
    for stdin in (b"print(debug.traceback('stdin'))", b"print(10)\nprint(2)\n",
                  b"warn('off');io.stderr:write(123)"):
        pair(stdin=stdin)
        pair("-", stdin=stdin)
    for value, status in (("nil", 0), ("0", 0), ("true", 0), ("false", 1), ("7", 7)):
        pair("-e", f"os.exit({value},true)", status=status)
    close = "local f <close> = setmetatable({},{__close=function(_,e)print('done',e)end});"
    pair("-e", close)
    pair("-e", close + "error('err')", status=1)
    pair("-e", close + "os.exit(true,true)")
    pair("-e", close + "os.exit(false,true)", status=1)

    # Exercise the fixed-buffer read path independently of which line editor
    # the host has installed. -E must ignore the override.
    missing = {"LUA_READLINELIB": "./missing-readline.so"}
    pair("-i", "-e", "", stdin=b"x +\n", env=missing)
    pair("-W", "-i", "-e", "print(1)", stdin=b"2+3\n", env=missing)
    pair("-E", "-W", "-i", stdin=b" \n", env=missing)
    pair("-i", "-e", "print(3)", "first.lua", "arg", stdin=b"5\n", env=missing)
    pair("-e", "debug.debug()", stdin=b"io.stderr:write(1000)\ncont\n")
    for init, stream in (
        ("print=nil", "10\n"),
        ("print=function() error({}) end", "1\n"),
        ("print=function() error(321) end", "1\n"),
        ("print=function() error('bad') end", "1\n"),
        (r"print=function() error('bad\0rest') end", "1\n"),
        ("", "   \tlocal x\nlocal1=10\nlocal1+3\n"),
        ("", "\vlocal x\nlocality=4\nlocality\n"),
        ("", "local\nx=1\nprint(x)\n"),
        ("_PROMPT='' _PROMPT2=''", "(6*2-6) -- hi\na =\n10\nprint(a)\na"),
        ("_PROMPT='' _PROMPT2=''", "a = [[b\nc\nd\ne]]\na"),
        ("", "a.\n"), ("", "if false then\n"),
        ("_PROMPT='p '", " --\na=2\n"),
        ("_PROMPT=true", "1\n"),
        ("_PROMPT=42;_PROMPT2=false", "x=\n10\nx\n"),
        (r"_PROMPT='\0X'", "1\n"),
        ("local c='X';_PROMPT=setmetatable({},{__tostring=function()c=c..'X';return c end})",
         " --\na=2\n"),
        ("", "error('bad')\n2+3\n"), ("", "local a; a()\n3\n"),
        ("", "io.read()\nhello\n2+3\n"), ("", "io.write('hello');\n3\n"),
        ("", "x = 4\x00\nprint(x)\n"), ("", "1\r\n2\r\n"),
        ("", "function f()\nreturn 5\nend\nf()\n"),
        ("", "a=1\nreturn 1,2,3\na\n"), ("", "--" + "x"*513 + "\nprint(1)\n"),
    ):
        pair("-i", "-e", init, stdin=stream.encode(), env=missing)
    for prompt, body, stream in (("_PROMPT", "error('oops')", b"1\n"),
                                 ("_PROMPT", "return {}", b"1\n"),
                                 ("_PROMPT2", "error('oops')", b"x=\n10\n")):
        init = prompt + "=setmetatable({},{__tostring=function()" + body + " end})"
        pair("-i", "-e", init, stdin=stream, env=missing, status=1)
    # Closing from inside __gc must drain the remaining queue even when
    # normal collection is blocked. A later nested exit owns the exit code.
    shutdown = """collectgarbage('stop')
local function mark(tag, status, close)
  setmetatable({}, {__gc=function()
    print(tag, collectgarbage('isrunning') or false)
    if status then os.exit(status, close) end
  end})
end
mark('last')
"""
    for body, status in (
        ("mark('first',7,true)", 7),
        ("mark('first',9,true);collectgarbage()", 9),
        ("mark('first',5,false)", 5),
        ("mark('second',7,true);mark('first',8,true)", 7),
        ("setmetatable({},{__gc=function()error('failure')end});mark('first',7,true)", 7),
        ("setmetatable({},{__gc=function()mark('late');os.exit(0,true)end})", 0),
        ("local x <close> = setmetatable({},{__close=function()print('cleanup')end});"
         "mark('first',0,true)", 0),
    ):
        pair("-E", "-W", "-e", shutdown + body, status=status)
    print(f"{exact} CLI cases matched stdout, stderr and exit status.")


if __name__ == "__main__":
    src = Path(sys.argv[1]).resolve()
    rust = Path(sys.argv[2] if len(sys.argv) > 2 else "target/debug/lua").resolve()
    with tempfile.TemporaryDirectory(dir="target") as folder:
        check(src, rust, Path(folder))

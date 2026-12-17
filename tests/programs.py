"""Usage: python3 tests/programs.py /path/to/official/lua target/release/lua"""

import argparse
from pathlib import Path
import subprocess
from tempfile import TemporaryDirectory


CASES = [
    ("deep-recovery", "ok", """
        local function walk(n)
            if n == 0 then error("bottom", 0) end
            walk(n - 1)
        end
        local ok, msg = pcall(walk, 20000)
        assert(not ok and msg == "bottom")
        for _ = 1, 8 do collectgarbage() end
        assert(collectgarbage("count") < 512)
        print("ok")
    """),
    ("wide-results", "ok", """
        local co = coroutine.create(function()
            return table.unpack({42}, 1, 150000)
        end)
        local ok, first = coroutine.resume(co)
        assert(ok and first == 42)
        co = nil
        for _ = 1, 8 do collectgarbage() end
        assert(collectgarbage("count") < 512)
        print("ok")
    """),
    ("module-diagnostics", "ok", """package.searchers = {}
local ok, msg = pcall(function() require("x") end)
assert(not ok and msg == "main.lua:2: module 'x' not found:", msg)
ok, msg = pcall(require, "x")
assert(not ok and msg == "module 'x' not found:", msg)
package.searchers = false
ok, msg = pcall(function() require("x") end)
assert(not ok and msg == "main.lua:7: 'package.searchers' must be a table", msg)
print("ok")
    """),
    ("module-cache", "1:2:1", """
        package.path = "./?.lua"
        local f = assert(io.open("counter.lua", "w"))
        f:write("local n=0; return function() n=n+1; return n end")
        f:close()
        local a = require("counter")
        local b = require("counter")
        package.loaded.counter = nil
        local c = require("counter")
        print(table.concat({a(), b(), c()}, ":"))
    """),
    ("log-reader", "2:9", r"""
        local f = assert(io.open("events", "w"))
        f:write("ok 2\nbad 5\nok 7\n")
        f:close()
        local count, total = 0, 0
        for line in io.lines("events") do
            local n = line:match("^ok (%d+)$")
            if n then count, total = count + 1, total + tonumber(n) end
        end
        print(count .. ":" .. total)
    """),
    ("binary-records", "010003410042020001ff:1,2", r"""
        local fmt = "<I2s1"
        local blob = string.pack(fmt, 1, "A\0B") .. string.pack(fmt, 2, "\255")
        local ids, pos = {}, 1
        while pos <= #blob do
            local id, payload, nextpos = string.unpack(fmt, blob, pos)
            assert(#payload > 0)
            ids[#ids+1], pos = id, nextpos
        end
        local hex = blob:gsub(".", function(c) return ("%02x"):format(c:byte()) end)
        print(hex .. ":" .. table.concat(ids, ","))
    """),
    ("producer", "4,16,36:dead", """
        local worker = coroutine.create(function(n)
            for i = 1, n do
                if i % 2 == 0 then coroutine.yield(i*i) end
            end
        end)
        local results = {}
        while coroutine.status(worker) ~= "dead" do
            local ok, value = coroutine.resume(worker, 6)
            assert(ok, value)
            if value then results[#results+1] = value end
        end
        print(table.concat(results, ",") .. ":" .. coroutine.status(worker))
    """),
    ("accounts", "75:35", """
        local Account = {}
        Account.__index = Account
        function Account:new(balance)
            return setmetatable({balance = balance}, self)
        end
        function Account:transfer(other, n)
            assert(self.balance >= n)
            self.balance = self.balance - n
            other.balance = other.balance + n
        end
        local a, b = Account:new(100), Account:new(10)
        a:transfer(b, 25)
        print(a.balance .. ":" .. b.balance)
    """),
    ("ranking", "a=5,b=5,c=1", """
        local totals, names = {}, {}
        for key, value in ("b:5 a:2 c:1 a:3"):gmatch("(%a):(%d+)") do
            totals[key] = (totals[key] or 0) + tonumber(value)
        end
        for name in pairs(totals) do names[#names+1] = name end
        table.sort(names, function(a,b)
            if totals[a] == totals[b] then return a < b end
            return totals[a] > totals[b]
        end)
        for i,k in ipairs(names) do names[i] = k .. "=" .. totals[k] end
        print(table.concat(names, ","))
    """),
    ("batch-recovery", "8,invalid:x,12", """
        local function parse(s)
            local n = tonumber(s)
            if not n then error({input=s}) end
            return n*2
        end
        local results = {}
        for i,s in ipairs({"4","x","6"}) do
            local ok, value = xpcall(parse, function(e) return "invalid:" .. e.input end, s)
            assert(ok == (i ~= 2))
            results[i] = value
        end
        print(table.concat(results, ","))
    """),
    ("transaction", "rollback,commit", """
        local audit = {}
        local function transaction(fail)
            local guard <close> = setmetatable({}, {__close=function(_, err)
                audit[#audit+1] = err and "rollback" or "commit"
            end})
            if fail then error("cancel") end
        end
        assert(not pcall(transaction, true))
        transaction(false)
        print(table.concat(audit, ","))
    """),
    ("template", "Hello Lua, {unknown}!", """
        local fields = {name="Lua"}
        local out = ("Hello {name}, {unknown}!"):gsub("{(%w+)}", fields)
        print(out)
    """),
    ("unicode-slice", "4:猫🌙", """
        local s = "A猫🌙Z"
        print(utf8.len(s) .. ":" .. s:sub(utf8.offset(s,2), utf8.offset(s,4)-1))
    """),
    ("formula", "42:nil", """
        local f = assert(load("return price * qty, os", "invoice", "t",
                              {price=7, qty=6}))
        local total, lib = f()
        print(total .. ":" .. type(lib))
    """),
    ("memoization", "6765:19", """
        local cache, calls = {[0]=0,[1]=1}, 0
        local function fib(n)
            if not cache[n] then
                calls = calls + 1
                cache[n] = fib(n-1) + fib(n-2)
            end
            return cache[n]
        end
        assert(fib(20) == fib(20))
        print(cache[20] .. ":" .. calls)
    """),
    ("callback-queue", "3:open:nil:42", """
        local function defer(fn, ...)
            local args = table.pack(...)
            return function() return fn(table.unpack(args, 1, args.n)) end
        end
        local run = defer(function(...)
            local event, extra, id = ...
            return select("#", ...) .. ":" .. event .. ":" .. type(extra) .. ":" .. id
        end, "open", nil, 42)
        print(run())
    """),
]


def check(binary, source, expected):
    with TemporaryDirectory(prefix="lua-program-") as work:
        Path(work, "main.lua").write_text(source, encoding="utf-8")
        try:
            result = subprocess.run(
                [binary, "-E", "main.lua"], cwd=work, timeout=5,
                stdin=subprocess.DEVNULL, capture_output=True, env={"LC_ALL": "C"},
            )
        except (OSError, subprocess.TimeoutExpired) as exc:
            return str(exc)
        want = (expected + "\n").encode("utf-8")
        if result.returncode or result.stdout != want or result.stderr:
            return (f"exit={result.returncode}, expected={want!r}, "
                    f"stdout={result.stdout!r}, stderr={result.stderr!r}")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("official", type=Path)
    parser.add_argument("candidate", type=Path)
    args = parser.parse_args()
    failures = 0
    for label, binary in vars(args).items():
        binary = binary.resolve(strict=True)
        failed = 0
        for name, expected, source in CASES:
            error = check(binary, source, expected)
            if error:
                print(f"FAIL {label} {name}: {error}")
                failed += 1
        print(f"{label}: {len(CASES)-failed}/{len(CASES)} passed")
        failures += failed
    return int(failures != 0)


if __name__ == "__main__":
    raise SystemExit(main())

"""Deterministic source, full/stripped bytecode and reverse-host execution."""
from pathlib import Path
import random
import subprocess
import sys
import tempfile

SEED = 551
COUNT = 256


def generate(rng, depth):
    if depth == 0 or rng.randrange(5) == 0:
        return rng.choice(("x", "i", "t[1]", "t.v", "bias", "-128", "127",
                           "65536", "0x7fffffffffffffff", "0", "-1"))
    op = rng.choice(("+", "-", "*", "&", "|", "~", ">>", "<<"))
    return f"({generate(rng, depth-1)} {op} {generate(rng, depth-1)})"


def program(rng):
    a, b = (generate(rng, rng.randint(2, 5)) for _ in range(2))
    return f"""local x, bias = ...
local t = {{x, v=bias}}
local closed = 0
local mt = {{__close=function() closed=closed+1 end}}
local function step(i)
  local g <close> = setmetatable({{}}, mt)
  if (x & 1) == 0 then x = {a} else x = {b} end
  return x
end
for i=1,13 do t[1]=step(i) end
assert(closed==13)
return x, closed
"""


DRIVER = """
local mode, prefix, count = ...
for i=1,tonumber(count) do
  local path = i..'.lua'
  local fn = assert(loadfile(path, 't'))
  local a,b = fn(i, -i)
  print(i,a,b)
  for _,strip in ipairs{false,true} do
    local dest = prefix..i..tostring(strip)
    if mode=='dump' then
      local file=assert(io.open(dest,'wb'))
      assert(file:write(string.dump(fn,strip)))
      assert(file:close())
    else
      local other=assert(loadfile(dest,'b'))
      local c,d=other(i,-i)
      assert(a==c and b==d, path)
    end
  end
end
"""


def run(host, mode, prefix, directory):
    return subprocess.check_output([host, "-E", "driver.lua", mode, prefix, str(COUNT)],
                                   cwd=directory, timeout=60)


def main(c, rs):
    rng = random.Random(SEED)
    with tempfile.TemporaryDirectory() as temp:
        root = Path(temp)
        (root / "driver.lua").write_text(DRIVER)
        for i in range(1, COUNT+1):
            (root / f"{i}.lua").write_text(program(rng))
        ref = run(c, "dump", "c", root)
        actual = run(rs, "dump", "rs", root)
        if actual != ref:
            raise ValueError("source execution differs")
        for path in root.glob("c[0-9]*"):
            if path.read_bytes() != (root / ("rs"+path.name[1:])).read_bytes():
                raise ValueError(f"bytecode differs at {path.name}, seed {SEED}")
        for host, prefix in ((c, "rs"), (rs, "c")):
            if run(host, "check", prefix, root) != ref:
                raise ValueError(f"cross-run differs on {host}")
    print(f"{COUNT} programs, {2*COUNT} identical chunks, {4*COUNT} cross-runs OK")


if __name__ == "__main__":
    main(*(Path(p).resolve(strict=True) for p in sys.argv[1:]))

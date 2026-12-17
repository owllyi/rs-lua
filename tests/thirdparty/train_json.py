"""Train on two verified pure-Lua codecs, separate from pipeline.lua."""
import os
from pathlib import Path
import subprocess
import sys
import tempfile

from runner import restrict, setup

CODE = r'''
local records = {}
for i=1,64 do
  records[i] = {title="row "..i.."\n\t", tags={"west","build"}, valid=i%3==1,
                meta={revision=i, cost=i/4}}
end
local wire = m.encode(records)
local count = 0
for pass=1,100 do
  local batch = m.decode(wire)
  for i,row in ipairs(batch) do
    assert(row.title=="row "..i.."\n\t" and row.tags[2]=="build")
    assert(row.meta.cost==i/4 and row.valid==(i%3==1))
    count = count + row.meta.revision
  end
  wire = m.encode(batch)
end
assert(count==208000)
print(count)
'''


def main():
    binary = Path(sys.argv[1]).resolve(strict=True)
    out = Path(sys.argv[2]).resolve(strict=True)
    cases = Path(__file__).with_name("cases").read_text().splitlines()
    paths = {row.split()[0]: row.split()[1] for row in cases}
    for pkg in ("dkjson", "lunajson"):
        profile = out / (pkg + ".profraw")
        code = setup(pkg, paths[pkg]) + ";" + CODE
        with tempfile.TemporaryDirectory() as tmp:
            result = subprocess.check_output(
                [binary, "-E", "-e", code], cwd=tmp, stdin=subprocess.DEVNULL,
                env={"LC_ALL": "C", "LLVM_PROFILE_FILE": os.fspath(profile)},
                preexec_fn=restrict, timeout=90, text=True)
        if result.strip() != "208000" or not profile.stat().st_size:
            raise ValueError(f"Invalid training run for {pkg}")


if __name__ == "__main__":
    main()

"""Run in the verified LuaRocks directory with two -pg hosts."""
import os
from pathlib import Path
import subprocess
import sys
import tempfile

from fixture import fixed_decode
from runner import restrict, setup

if len(sys.argv)!=4:
    raise SystemExit("sample_cpu.py C_HOST RUST_HOST OUTPUT_DIRECTORY")
out=Path(sys.argv[3]).resolve()
out.mkdir(exist_ok=True)
os.sched_setaffinity(0,{1})
pattern=next(line.split()[1] for line in Path(__file__).with_name("cases").read_text().splitlines()
             if line.split()[0]=="json.lua")
script=setup("json.lua",pattern)+";"+fixed_decode()+"""
work()
collectgarbage()
local total=0
for i=1,12000 do total=total+work() end
print(total)
"""
for name,host in zip(("c","rust"),sys.argv[1:3]):
    path=Path(host).resolve(strict=True)
    with tempfile.TemporaryDirectory(dir=".") as tmp:
        result=subprocess.run([path,"-E","-e",script],cwd=tmp,env={"LC_ALL":"C"},
            stdin=subprocess.DEVNULL,capture_output=True,timeout=90,preexec_fn=restrict,check=True)
        if result.stderr or int(result.stdout)!=12000*528:
            raise RuntimeError((result.stderr,result.stdout))
        report=subprocess.check_output(["gprof","-p","-b",path,"gmon.out"],cwd=tmp,
                                       env={"LC_ALL":"C"},timeout=15)
        if b"seconds" not in report or b"no time accumulated" in report:
            raise RuntimeError("no profile samples")
        (out/(name+".txt")).write_bytes(report)

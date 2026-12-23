"""Separate the dominant ADD and taken FORLOOP on a short shared luac chunk."""
import argparse
import csv
from pathlib import Path
import subprocess
import sys
import tempfile
from collections import Counter

from base_ir import disassemble, instruction_class, trace_segments
from v6_dispatch_map import rsp_counts


def run(luac, lackey, hosts, bias):
    out = csv.writer(sys.stdout, lineterminator="\n")
    out.writerow(["build","case","path","ir","compare","conditional","transfer",
                  "rsp_reads","rsp_writes","pc_blocks64","floating_ops"])
    with tempfile.TemporaryDirectory() as temp:
        work = Path(temp)
        for name, host in hosts.items():
            ins = disassemble(host)
            loops = []
            for case, token, initial in [("p01","20000000","0"),("p04","5000000","0.5")]:
                source = (Path("tests/lua") / (case+".lua")).read_text()
                # Leave loop instructions unchanged. Print an integer because
                # trace_segments checks the final field as an integer.
                body, result = source.rsplit("return ", 1)
                if body.count(token) != 1 or initial not in body:
                    raise ValueError("Unexpected fixture")
                body = body.replace(token,"24") + "print(math.floor(2*" + result.strip() + "))"
                chunk = work / (case+".lc")
                subprocess.run([luac, "-o", chunk, "-"],input=body.encode(),check=True)
                paths = trace_segments(lackey, host, chunk, ins, bias, 600 + (case == "p04"))
                for freq, label in [(24,"ADD"),(23,"FORLOOP")]:
                    path, = [p for p,n in paths.items() if n == freq]
                    if label == "FORLOOP":
                        loops.append(path)
                    tags = Counter(instruction_class(*ins[pc][1:]) for pc in path)
                    floating = [ins[pc][1] for pc in path if "xmm" in ins[pc][2]]
                    out.writerow([name,case,label,len(path),tags["compare"],tags["conditional"],
                                  tags["transfer"],*rsp_counts(ins,path),len({pc//64 for pc in path}),
                                  " ".join(floating)])
            if loops[0] != loops[1]:
                raise ValueError("Taken FORLOOP differs between the two cases")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("luac",type=Path)
    parser.add_argument("lackey",type=Path)
    parser.add_argument("builds",nargs="+",metavar="NAME=BINARY")
    parser.add_argument("--bias",type=lambda s:int(s,0),default=0x4800000)
    args = parser.parse_args()
    inputs = {}
    for build in args.builds:
        name, _, value = build.partition("=")
        if not name or not value or name in inputs:
            parser.error("Each build must have a unique name and a binary")
        inputs[name] = Path(value).resolve(strict=True)
    run(args.luac.resolve(),args.lackey.resolve(),inputs,args.bias)

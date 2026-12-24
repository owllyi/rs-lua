"""Count exact dispatch paths of ADD, taken FORLOOP and GETTABLE on Linux x86-64."""
import csv
import sys
import subprocess
import tempfile
from pathlib import Path
from collections import Counter
from base_ir import disassemble, instruction_class, trace_segments
from v6_dispatch_map import rsp_counts

luac, vg, *hosts = sys.argv[1:]
writer = csv.writer(sys.stdout, lineterminator="\n")
writer.writerow("host case path ir read_rsp write_rsp compares conditional calls".split())
with tempfile.TemporaryDirectory() as tmp:
    chunk = Path(tmp) / "probe.lc"
    for host in hosts:
        ins = disassemble(host)
        for case in ("sum", "array"):
            array = ",".join(map(str, range(1, 25)))
            term = "i" if case == "sum" else "a[i]"
            body = f"local a={{{array}}}; local s=0; for i=1,24 do s=s+{term} end print(s)"
            subprocess.run([luac, "-o", chunk, "-"], input=body.encode(), check=True)
            paths = trace_segments(vg, host, chunk, ins, 0x108000, 300)
            hot = [(p,n) for p,n in paths.items() if n in (23, 24)]
            if len(hot) != (2 if case == "sum" else 3):
                raise ValueError((host, case, [(len(p),n) for p,n in paths.most_common(5)]))
            for path, n in hot:
                assert n in (23,24)
                label = "FORLOOP" if n == 23 else ("ADD" if case == "sum" or
                    path[0] == add_pc else "GETTABLE")
                if case == "sum" and n == 24:
                    add_pc = path[0]
                tags = Counter(instruction_class(*ins[x][1:]) for x in path)
                writer.writerow([Path(host).name, case, label, len(path), *rsp_counts(ins,path),
                                 tags["compare"], tags["conditional"],
                                 sum(ins[x][1] == "call" for x in path)])
                print(Path(host).name, case, label, file=sys.stderr)
                for x in path:
                    fn, op, args = ins[x]
                    print(f"{x:x} {op} {args.strip()}   # {fn}", file=sys.stderr)
        sys.stdout.flush()

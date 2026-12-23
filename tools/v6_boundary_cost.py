"""Check work moved across VM boundaries using whole-process Callgrind slopes."""
import argparse
import csv
from pathlib import Path
import subprocess
import sys
import tempfile

# Each iteration contributes i to the sum. Avoid allocations in the body
# except for the vararg or metamethod implementation under observation.
CASES = {
    "read": ("local t={1}", "sum=sum+t[1]*i"),
    "write": ("local t={0}", "t[1]=i; sum=sum+t[1]"),
    "length": ("local t={1}", "sum=sum+#t*i"),
    "vararg": ("local function f(...) return ... end", "sum=sum+f(i)"),
    "meta": ("local t=setmetatable({}, {__add=function(_, x) return x end})",
             "sum=sum+(t+i)"),
    "generic": ("local function iter(n,x) if x<n then return x+1 end end",
                "for x in iter,1,0 do sum=sum+x*i end"),
}
LIMITS = (500, 10500)


def measure(wrapper, host, chunk, out, n):
    out.unlink(missing_ok=True)
    proc = subprocess.run(["bash", wrapper, out, host, "-E", chunk, str(n)],
                          check=True, text=True, capture_output=True, timeout=120)
    if int(proc.stdout) != n*(n+1)//2:
        raise ValueError((chunk, host, n, proc.stdout))
    lines = out.read_text().splitlines()
    total, = [int(line.split()[1]) for line in lines if line.startswith("totals:")]
    if "events: Ir" not in lines or total <= 0:
        raise ValueError("Unexpected profile")
    return total


def main():
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("luac", type=Path)
    ap.add_argument("wrapper", type=Path)
    ap.add_argument("builds", nargs="+", metavar="NAME=BINARY")
    args = ap.parse_args()
    hosts = {}
    for build in args.builds:
        label, _, binary = build.partition("=")
        if not label or not binary or label in hosts:
            ap.error("Expected one binary per unique label")
        hosts[label] = Path(binary).resolve(strict=True)
    w = csv.writer(sys.stdout, lineterminator="\n")
    w.writerow(["case", "host", "short_ir", "long_ir", "extra_iterations", "ir_per_iteration"])
    with tempfile.TemporaryDirectory() as tmp:
        for name, (setup, body) in CASES.items():
            chunk = Path(tmp)/(name + ".lc")
            source = (f"local n=tonumber(arg[1])\n{setup}\nlocal sum=0\n"
                      f"for i=1,n do {body} end\nprint(sum)")
            subprocess.run([args.luac, "-s", "-o", chunk, "-"], input=source,
                           check=True, text=True)
            for label, host in hosts.items():
                lo, hi = [measure(args.wrapper, host, chunk, Path(tmp)/"out", n) for n in LIMITS]
                count = LIMITS[1] - LIMITS[0]
                w.writerow([name, label, lo, hi, count, round((hi-lo)/count, 3)])
                sys.stdout.flush()


if __name__ == "__main__":
    main()

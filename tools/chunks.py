"""Compile trusted tests without running them and compare both binary formats."""
import subprocess
import sys
from pathlib import Path

compiler, corpus = sys.argv[1:]
out = Path("target/chunks")
out.mkdir(exist_ok=True)
sources = sorted(Path(corpus).glob("*.lua"))
if not sources:
    raise SystemExit("no Lua sources")
# LOADKX is emitted after exhausting the 17-bit Bx constant range.
extra = out / "large-pool.lua"
with extra.open("w") as f:
    f.write("local x\n")
    for i in range((1 << 17) + 1):
        f.write(f"x={100000+i}\n")
    f.write("return x\n")
opcodes = set()
total_bytes = 0
for src in [*sources, extra]:
    full, small, back, stripped = [out / (src.stem + "." + ext)
                                   for ext in ("full", "small", "back", "strip")]
    for dest, flags in ((full, []), (small, ["-s"])):
        subprocess.run([compiler, *flags, "-o", dest, src], check=True)
        total_bytes += dest.stat().st_size
    observed = subprocess.check_output(["target/debug/examples/roundtrip",
                                        full, small, back, stripped], text=True)
    if src == extra:
        print(f"Official corpus: {len(sources)} files, {2*len(sources)} inputs, "
              f"{len(opcodes)}/85 opcode IDs, missing {sorted(set(range(85))-opcodes)}")
        if "4" not in observed.split():
            raise SystemExit("LOADKX not emitted")
    opcodes.update(map(int, observed.split()))
    for a, b in ((full, back), (small, stripped)):
        x, y = a.read_bytes(), b.read_bytes()
        if x != y:
            offset = next((i for i, (v, w) in enumerate(zip(x, y)) if v != w),
                          min(len(x), len(y)))
            raise SystemExit(f"{src.name} {b.suffix} differs at offset {offset}")
        subprocess.run([compiler, "-p", b], check=True)
print(f"Including generated large pool: {len(sources)+1} files, {2*len(sources)+2} inputs, "
      f"{total_bytes} bytes, {len(opcodes)}/85 opcode IDs, "
      f"missing {sorted(set(range(85))-opcodes)}")
print("Round-trip, strip and C reload OK. No Lua program was executed.")

"""Run each reviewed suite chunk on the other engine and compare to source."""
import csv
from hashlib import sha256
from pathlib import Path
import subprocess
import sys
import tempfile

from official import (DEPENDENCIES, MODULES, REVIEWED, ROOT, checked_bytes,
                      reviewed, run)

# all.lua:146-155, 177, 194, 197, 199. It also runs some files directly.
# For this separate cross-check we reload full chunks for those files too.
STRIPPED = {"code.lua", "goto.lua", "sort.lua", "verybig.lua"}


def compile_chunk(luac, name, data, stripped):
    with tempfile.TemporaryDirectory(dir=ROOT / "target") as work:
        (Path(work) / name).write_bytes(data)
        flags = ["-s"] if stripped else []
        proc = subprocess.run([luac, *flags, "-o", "-", name], cwd=work,
                              env={"LC_ALL": "C"}, stdin=subprocess.DEVNULL,
                              capture_output=True, timeout=10)
    if (proc.returncode or proc.stderr or not proc.stdout.startswith(b"\x1bLua")
            or len(proc.stdout) >= 1 << 20):
        raise ValueError(f"compiler {luac.name} returned {proc.returncode}: {proc.stderr[:192]!r}")
    return proc.stdout


def main(tests, src, tools, hosts, dest):
    reference, candidate = src.resolve() / "luac", tools.resolve() / "luac"
    hosts = hosts.resolve()
    if reference.samefile(candidate):
        raise SystemExit("expected separate compiler executables")
    rows, failed = [], []
    for name, (_, role) in REVIEWED.items():
        if role != "suite":
            continue
        try:
            raw = reviewed(tests, name)
            helper = reviewed(tests, DEPENDENCIES[name]) if name in DEPENDENCIES else None
            modules = {}
            if name == "attrib.lua":
                for filename, (target, digest) in MODULES.items():
                    modules[target] = checked_bytes(tests / "libs" / filename, digest)
            # Some tests need debug information at run time. Check both
            # encodings and both loaders before executing the suite variant.
            for stripped in (False, True):
                variant = "stripped" if stripped else "full"
                left = compile_chunk(reference, name, raw, stripped)
                right = compile_chunk(candidate, name, raw, stripped)
                if left != right:
                    raise ValueError(f"{variant} compiler output differs")
                for loader, chunk in ((reference, right), (candidate, left)):
                    if compile_chunk(loader, name, chunk, stripped) != chunk:
                        raise ValueError(f"{variant} round trip differs in {loader}")
                if stripped == (name in STRIPPED):
                    c, rs = left, right
            expected, src_msg = run(hosts / "cross-text-c", name, raw, helper, modules)
            actual_c, c_msg = run(hosts / "cross-c", name, rs, helper, modules)
            actual_rs, rs_msg = run(hosts / "cross-rs", name, c, helper, modules)
            if None in (expected, actual_c, actual_rs):
                raise ValueError(f"source: {src_msg}, Rust to C: {c_msg}, C to Rust: {rs_msg}")
            if not expected == actual_c == actual_rs:
                raise ValueError("normalized output mismatch")
            mode = "stripped" if name in STRIPPED else "full"
            rows.append((name, mode, len(c), sha256(c).hexdigest(), len(expected),
                         sha256(expected).hexdigest()))
            print(f"{name} {mode} {len(c)} bytes: both directions matched source", flush=True)
        except (OSError, ValueError, subprocess.SubprocessError) as exc:
            failed.append(name)
            print(f"{name} failed: {exc}", flush=True)
    if failed or not rows or not STRIPPED.issubset(row[0] for row in rows):
        raise SystemExit(f"cross-load check incomplete: {failed}")
    with dest.open("w", newline="") as out:
        writer = csv.writer(out, lineterminator="\n")
        writer.writerow(["script", "mode", "chunk_bytes", "chunk_sha256",
                         "normalized_bytes", "normalized_sha256"])
        writer.writerows(rows)
    print(f"{len(rows)*2} compiler comparisons, {len(rows)*4} cross-loader round trips matched")
    print(f"{len(rows)} source references, {len(rows)*2} cross-engine executions matched")


if __name__ == "__main__":
    if len(sys.argv) != 6:
        raise SystemExit("usage: official_cross.py TESTS SRC RUST_BIN HOSTS OUTPUT")
    main(*map(Path, sys.argv[1:]))

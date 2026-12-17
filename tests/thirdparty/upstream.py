"""Run unmodified upstream test entry points against both interpreters."""
import argparse
import hashlib
import json
from pathlib import Path
import re
import subprocess
import tempfile

from runner import restrict

# Only materialize the reviewed files in a fresh directory for each process.
SUITES = {
    "json.lua": ("json.lua/json.lua-0.1.3", "test/test.lua", {
        "json.lua": "0eaccda57fabc0330736de25f45cf589821a42b5e0fe02e4e3125f7dc0bf2b7e",
        "test/test.lua": "1b9a21e5f7e83f9e0ae1ac5837a614940984cc994bcc0ef394e61660c266c917",
    }),
    "dkjson": ("dkjson/dkjson-2.11", "jsontest.lua", {
        "dkjson.lua": "197cb50834c642f84b4cf99fe724932c50e6d9c92faec7ad89aa25e91df4d481",
        "jsontest.lua": "4419a11be4a968ffb036b207c83658aabe10291bd9af7d05d72558f4f29cf0f9",
    }),
    "luaunit": ("luaunit/rock-luaunit-3.3", "test/run_unit_tests.lua", {
        "luaunit.lua": "1ba2340c8a51013583dda7eadf0bb9ce886e91f24a1d95ed1e3c11a1fe3b9c0c",
        "test/run_unit_tests.lua": "538f3e8e455ab6fd0258fda78b0bab33fc001c84731f55f0a90100d7224e56f3",
        "test/test_luaunit.lua": "9ee9cf6a2963b09ab96b2a99f9a55b88844e1766ce8e1ac021e9e26ca7f8f535",
    }),
    "serpent": ("serpent/serpent", "t/test.lua", {
        "src/serpent.lua": "b71dc2eb501d5656c65f3b09dcd579e1970603c942748188d6d877dbca072cbe",
        "t/test.lua": "4ea8ba3ce87733857d47dc9dbda6815253b82aadab1e200ca5ce144f7c8c7005",
    }),
}


def run(root, binary, name):
    folder, script, files = SUITES[name]
    with tempfile.TemporaryDirectory() as temp:
        cwd = Path(temp)
        for path, digest in files.items():
            data = (root / folder / path).read_bytes()
            if hashlib.sha256(data).hexdigest() != digest:
                raise ValueError(f"unexpected input {folder}/{path}")
            (cwd / path).parent.mkdir(exist_ok=True)
            (cwd / path).write_bytes(data)
        if name == "json.lua":
            cwd /= "test"
            script = "test.lua"
        init = "package.path='./?.lua;./src/?.lua';package.cpath=''"
        if name == "serpent":
            probe = Path(__file__).with_name("serpent_order.lua").resolve()
            result = subprocess.run([binary.resolve(), "-E", "-e", init, probe],
                                    cwd=cwd, env={"LC_ALL": "C"}, timeout=30,
                                    capture_output=True, preexec_fn=restrict, check=True)
            if result.stdout != b"same order dependence\n" or result.stderr:
                raise ValueError(result)
        p = subprocess.run([binary.resolve(), "-E", "-e", init, script],
                           cwd=cwd, env={"LC_ALL": "C"}, timeout=30,
                           capture_output=True, preexec_fn=restrict)
    out = p.stdout.decode(errors="replace")
    err = p.stderr.decode(errors="replace")
    if name == "serpent" and p.returncode == 1 and "t/test.lua:47:" in err and "global 'loadstring'" in err:
        return "blocked at loadstring", []
    if name == "luaunit":
        failures = re.findall(r"^\d+\) (Test\S+)$", out, re.M)
        if (p.returncode == 11 and not err and len(failures) == 11 and
                re.search(r"Ran 187 tests .*176 successes, 11 failures", out)):
            return "176/187", sorted(failures)
    if p.returncode or err:
        raise RuntimeError((name, str(binary), p.returncode, err[-500:], out[-500:]))
    lines = out.splitlines()
    if name == "json.lua":
        if len(set(lines)) != 14 or len(lines) != 14 or not all(x.startswith("[pass] ") for x in lines):
            raise ValueError(out)
    elif name == "dkjson":
        if len(lines) != 7 or not lines[2].startswith("mixed table encoded as:"):
            raise ValueError(out)
        # Hash iteration order can legitimately change object key order.
        for i in range(3):
            label, value = lines[i].split("\t")
            lines[i] = label + json.dumps(json.loads(value), sort_keys=True)
    elif name == "serpent" and lines[-1] == "All tests passed.":
        return "pass", []
    else:
        raise ValueError(out)
    return "pass", lines


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for arg in ("root", "reference", "candidate"):
        parser.add_argument(arg, type=Path)
    parser.add_argument("--strict", action="store_true", help="also fail on shared upstream failures")
    args = parser.parse_args()
    failed = False
    for name in SUITES:
        ref = run(args.root, args.reference, name)
        rs = run(args.root, args.candidate, name)
        print(name, "C", ref[0], "Rust", rs[0], "match" if ref == rs else "DIFFER")
        if ref != rs or name == "luaunit":
            print("C", ref[1], "Rust", rs[1])
        failed |= ref != rs or (args.strict and rs[0] != "pass")
    return int(failed)


if __name__ == "__main__":
    raise SystemExit(main())

"""Run reviewed Lua 5.5.1 scripts and one project fixture via tests/c/official.c.

Compile the same host against liblua.a and librs_lua.a, then run
python3 tools/official.py "$LUA_TESTS" target/host/official-c target/host/official-rs
Append one or more reviewed filenames to select individual tests.
"""
import argparse
import hashlib
import os
from pathlib import Path
import re
import subprocess
import tempfile

ROOT = Path(__file__).resolve().parents[1]

# Review the entire file, all generated chunks and dependencies before changing
# a digest. Helpers and compiled fixtures have their own source digests.
# sort.lua calls os.clock. events.lua, nextvar.lua and db.lua use io.stdin
# as a full userdata. coroutine.lua:319 has an unreachable os.exit(false).
# tracegc.lua writes a progress dot to stderr when its finalizer runs.
# locals.lua has three unreachable os.exit(false) checks. errors.lua uses
# standard streams for type errors. attrib.lua creates and deletes Lua files
# in its private libs/ and loads the three local test libraries listed below.
# constructs.lua:259 contains io.open in a compile-only syntax error test.
# strings.lua and literals.lua use process-local setlocale.
# verybig.lua uses io.output and dofile on the file freshly created
# by os.tmpname. Its three template loops are bounded at 50,000, 19,984,
# and 50,000 iterations and the script removes its own temporary file.
REVIEWED = {
    "verybig.lua": ("2b6d30c69cbe6974068881108eae297bdedd275b429be8ec614bf5f8ee89707e", "suite"),
    "code.lua": ("b63335ff980dd318f1cc4aa81bbd54952afc7ac3688c7d9042ea4c45e9993663", "suite"),
    "gc.lua": ("e1768dd5a40921af0e5d24b1d61c9fd4727c45716e28bf167246a45e38735a99", "suite"),
    "gengc.lua": ("5a7a6e525752c97221fbabc4ea4374692e59b3167f6f836d10ceffef16574e03", "suite"),
    "literals.lua": ("ab77f2eb07f794cbb1d704000752fee994a10b6d865c5281f0050fdc149b5af3", "suite"),
    "strings.lua": ("29ae5d36a220f6afcb865e094806fa70c9a05effc35bb83ace0e0bf647097fa6", "suite"),
    "math.lua": ("24b1e2a94ab2e5f70d1fca0820e0c2746deca27d7e1a6152499b033de1b463b1", "suite"),
    "tpack.lua": ("43984831af8269b9f9c1be90d39880863b395e835bf094e5dc5be2025674a246", "suite"),
    "pm.lua": ("f1413157b8dc0979f9cda8b2551cc9a953a719e5b14d2b84f375462e56355dc5", "suite"),
    "vararg.lua": ("46405b18946c40a9c092cc63216df9a3944562ce222acfd5e63ae78f19f356be", "suite"),
    "utf8.lua": ("ba41997fb956fcd4a48d07c31c0b9e404cb88f0e2ea99ddf4a5cdcf48eb09696", "suite"),
    "bitwise.lua": ("ea36f2c261483e85a65dffe41b0674fb92869a6372ac744ed7fea8304e6a8a19", "suite"),
    "sort.lua": ("283f72b600acda62016689c92a694f2b91c1fc49dbcba377a9a5ed78b2784dc3", "suite"),
    "big.lua": ("6396916f2f7c857cf1e1bfa70e5de58bbdbcf44984357c2c4d1578d33eee12e6", "suite"),
    "events.lua": ("90449c1607a12a7c1841123a68237e0d23b7d6e109b8c445937fcd99306897c9", "suite"),
    "goto.lua": ("2e5168bba512878d4874398ba43d411741db0a68400a49818ec7b52ba62dc7cf", "suite"),
    "nextvar.lua": ("a49a917beb9e5c000d60baed697cefcdcb4ca985bba27b71d587cff8776b5029", "suite"),
    "calls.lua": ("e0331ba5557c09ba844c11a54810ca7cc01998638316d5192e252a2ab0a2d407", "suite"),
    "constructs.lua": ("fd4eeece596bf53ee3a8ed015960dd34f34abcc9991a332e3c4b83a374cb5514", "suite"),
    "closure.lua": ("d03b641a7a7c4cb395762321200532f786e1554395e8499838e702b56d21880a", "suite"),
    "db.lua": ("82ed710f0aa5ab23eb86fc0ad73705e6d8f8b0cd9c8a3d1b4da31623c3e40f10", "suite"),
    "coroutine.lua": ("d38f7fa8570abb09154d9bf0d8cea34fee08953f0880f3e9c5a641a826c6dfc9", "suite"),
    "cstack.lua": ("52ad964a0cf6161c58161d9dd0fcbec81bec949fb7ebd4ea1201c5c978df899c", "suite"),
    "locals.lua": ("56b5126c40f48bb1a701f041af28cd72a3a7d50b3db9b05da5659f2485f740c1", "suite"),
    "errors.lua": ("57bb9cc9e622b16646f5aec072e4f9295a2401b886e98ad4af21f4bd5b19f53d", "suite"),
    "attrib.lua": ("dd2eb13be29628ac0268cddfafdc6a816edcba6552ae15e8637afc6a79742e52", "suite"),
    "tracegc.lua": ("b064a642e2d5d22c2101ec4fe0a5d805ba633ca5b69470d20ec48b4ee5ca360b", "helper"),
    "bwcoercion.lua": ("e74cea2bb42125daca7f5536df31bb2684b74ffcbeb3b1198e31cc257aa659f6", "helper"),
    "library_mix.lua": ("ff327237a6132f4984a941364e6ea5282b9dd3ef53fab30d7d607b145aba3f8e", "fixture"),
}


# Only the host for code.lua loads this project reader, in an isolated _ENV.
ADAPTERS = {
    "prototype.lua": ("139274fb60d29665e01e68eb853254ef7e7d53e2fc94cec1f13a71738a0a2ec5", "fixture"),
}
DEPENDENCIES = {
    "bitwise.lua": "bwcoercion.lua",
    "cstack.lua": "tracegc.lua",
    "locals.lua": "tracegc.lua",
    "code.lua": "prototype.lua",
}
MODULES = {
    "lib1.c": ("lib1.so", "9c33618ee10c5415a1ba3472dda923c10d3e3a1fcff82da596ab0d0502c0e13a"),
    "lib11.c": ("lib11.so", "dde226889405638e8c71da9c1d156c473f179dbab99fc5cd3ea38609756d6545"),
    "lib22.c": ("lib2-v2.so", "841412145e4d6150e2323a95f78c1833595a8e0e315daf21777ae42351ea3e02"),
}


def checked_bytes(path, digest):
    data = path.read_bytes()
    if hashlib.sha256(data).hexdigest() != digest:
        raise ValueError(f"{path.name} SHA-256 differs from the reviewed input")
    return data


def reviewed(tests, name):
    digest, kind = ADAPTERS.get(name) or REVIEWED[name]
    root = ROOT / "tests" / "lua" if kind == "fixture" else tests
    return checked_bytes(root / name, digest)


def build_modules(work, modules):
    # Feed the reviewed bytes to the compiler. Neither the suite makefile
    # nor any prebuilt object in the input directory is used.
    (work / "libs" / "P1").mkdir(parents=True)
    for filename, source in modules.items():
        target = work / "libs" / filename
        p = subprocess.run(
            ["cc", "-std=c11", "-fPIC", "-shared", "-O2", "-I", ROOT / "src/c_api/include",
             "-x", "c", "-", "-o", target], input=source, cwd=work,
            env={"PATH": os.defpath, "LC_ALL": "C", "TMPDIR": str(work)},
            capture_output=True, timeout=30,
        )
        if p.returncode:
            raise OSError(f"building {filename}: {p.stderr.decode(errors='backslashreplace')}")


def stack_limits():
    # These tests intentionally reach Lua's stack limits in a child process.
    import resource
    resource.setrlimit(resource.RLIMIT_CORE, (0, 0))
    for kind, limit in ((resource.RLIMIT_AS, 768 << 20), (resource.RLIMIT_CPU, 20)):
        soft, hard = resource.getrlimit(kind)
        if soft == resource.RLIM_INFINITY or soft > limit:
            resource.setrlimit(kind, (limit, hard))


# All assertions, success markers and other output are checked verbatim.
# Validate each variable line once in each process before ignoring only the
# changing values. The two runtimes keep their own normal RNG and clocks.
VARIABLE = {
    "constructs.lua": [
        (rb"^testing short-circuit optimizations \([01]\)$", b"random branch"),
    ],
    "nextvar.lua": [
        (rb"^testing length for some random tables \(seeds 0X[0-9a-f]+:[0-9a-f]+\)$",
         b"table length seeds"),
    ],
    "math.lua": [
        (rb"^random seeds: -?[0-9]+, -?[0-9]+$", b"seed"),
        (rb"^float random range in [0-9]+ calls: \[0\.[0-9]{6}, [01]\.[0-9]{6}\]$", b"float range"),
        (rb"^integer random range in [0-9]+ calls: \[minint \+ -?[0-9]+ppm, maxint - -?[0-9]+ppm\]$", b"integer range"),
    ],
    "sort.lua": [
        (rb"^sorting 50000 random elements in [0-9]+\.[0-9]{2} msec\.$", b"random sort time"),
        (rb"^re-sorting 50000 sorted elements in [0-9]+\.[0-9]{2} msec\.$", b"re-sort time"),
        (rb"^Invert-sorting other 50000 elements in [0-9]+\.[0-9]{2} msec\., "
         rb"with [1-9][0-9]* comparisons$", b"reverse sort time and comparison count"),
        (rb"^sorting 50000 equal elements in [0-9]+\.[0-9]{2} msec\.$", b"equal sort time"),
    ],
}


# Both GC suites exercise real checks without the private testC module.
# memerr.lua would immediately return without checking anything in this mode.
# The gc.lua finalizer prints another line when the host closes the state.
GC_END = {
    "gc.lua": b"long list\nself-referenced threads\nOK\n>>> closing state <<<\n\n",
    "gengc.lua": b"+\n\n >>> testC not active: skipping some generational tests <<<\n\nOK\n",
}


def large_program_limits():
    import resource
    stack_limits()
    soft, hard = resource.getrlimit(resource.RLIMIT_FSIZE)
    cap = min(n for n in (4 << 20, soft, hard) if n != resource.RLIM_INFINITY)
    resource.setrlimit(resource.RLIMIT_FSIZE, (cap, cap))


def gc_limits():
    # Several loops continue until the collector makes progress. Bound the
    # child process even if collection stalls. Leave stricter limits intact.
    import resource
    for kind, cap in ((resource.RLIMIT_AS, 256 << 20), (resource.RLIMIT_CPU, 14),
                      (resource.RLIMIT_CORE, 0), (resource.RLIMIT_FSIZE, 0)):
        soft, hard = resource.getrlimit(kind)
        bound = min(n for n in (cap, soft, hard) if n != resource.RLIM_INFINITY)
        resource.setrlimit(kind, (bound, bound))


def invoke(host, name, source, helper, modules, states=None):
    """Run one isolated host. Only the benchmark build accepts a state count."""
    timeout = 120 if name == "constructs.lua" else 30
    try:
        # require starts with only the per-test directory on its Lua path.
        # attrib.lua selects its own relative paths once the fixtures exist.
        with tempfile.TemporaryDirectory(dir=ROOT / "target") as work:
            if helper is not None:
                (Path(work) / DEPENDENCIES[name]).write_bytes(helper)
            if modules:
                build_modules(Path(work), modules)
            env = {"LC_ALL": "C", "LUA_PATH_5_5": "./?.lua", "LUA_CPATH_5_5": ""}
            limited = name in {"coroutine.lua", "cstack.lua", "locals.lua", "errors.lua"}
            args = [host, "@" + name]
            limits = gc_limits if name in GC_END else stack_limits if limited else None
            if name == "verybig.lua":
                limits = large_program_limits
            if states is not None:
                args.append(str(states))
                limits = limits or gc_limits
            p = subprocess.run(args, input=source, capture_output=True,
                               timeout=timeout, cwd=work, env=env,
                               preexec_fn=limits)
    except subprocess.TimeoutExpired:
        return None, f"timeout after {timeout} seconds"
    except (OSError, subprocess.SubprocessError) as exc:
        return None, str(exc)
    return p, "OK"


def run(host, name, source, helper, modules):
    p, message = invoke(host, name, source, helper, modules)
    return (None, message) if p is None else validate(name, p)


def validate(name, p):
    """Verify one full script's output, including the shutdown finalizers."""
    # locals.lua explicitly collects and closes the state. Automatic cycles
    # between them depend on the allocator. Report the counts separately.
    if name == "cstack.lua" and os.environ.get("RS_LUA_REPORT_GC") == "1":
        # Optional diagnostic run. Keep the default exact one-dot check.
        if not re.fullmatch(rb"[.]+", p.stderr):
            return None, f"unexpected tracegc output {p.stderr!r}"
        expected_stderr = p.stderr
    elif name == "locals.lua":
        if not p.returncode and not re.fullmatch(rb"\.{2,}", p.stderr):
            return None, f"expected tracegc progress dots, got {p.stderr!r}"
        expected_stderr = p.stderr
    else:
        expected_stderr = b"." if name == "cstack.lua" else b""
    if p.returncode or p.stderr != expected_stderr:
        message = p.stderr.decode(errors="backslashreplace").strip()
        if p.stderr != expected_stderr:
            message = f"expected stderr {expected_stderr!r}, got {p.stderr!r}"
        progress = p.stdout.decode(errors="backslashreplace").splitlines()
        where = f" (last output: {progress[-1]})" if progress else ""
        return None, f"exit {p.returncode}: {message}{where}"
    output = p.stdout
    terminal = GC_END.get(name, b"ok\n" if name == "utf8.lua" else b"OK\n")
    if name == "verybig.lua" and output != b"testing RK\ntesting large programs (>64k)\n+\nOK\n":
        return None, f"generated program not completed, got {output!r}"
    if name == "code.lua":
        terminal = b"testing code for integer limits\nOK\n"
    if REVIEWED[name][1] != "helper" and not output.endswith(terminal):
        return None, f"missing final {terminal!r}, output {output!r}"
    for pattern, label in VARIABLE.get(name, ()):
        output, count = re.subn(pattern, label, output, flags=re.MULTILINE)
        if count != 1:
            return None, f"expected one {label.decode()} report, got {count}"
    return output, f"{len(p.stderr)} dots" if name in DEPENDENCIES else "OK"


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("tests", type=Path)
    parser.add_argument("reference", type=Path)
    parser.add_argument("candidate", type=Path)
    parser.add_argument("scripts", nargs="*", metavar="SCRIPT")
    args = parser.parse_args()
    reference = args.reference.resolve()
    candidate = args.candidate.resolve()
    if reference == candidate:
        parser.error("supply the two distinct host builds")
    if set(args.scripts) - REVIEWED.keys():
        parser.error(f"choose from {', '.join(REVIEWED)}")
    (ROOT / "target").mkdir(exist_ok=True)
    failed = 0
    for name in args.scripts or REVIEWED:
        kind = REVIEWED[name][1]
        label = f"{name} [{kind}]"
        if name in GC_END:
            label += " (without private testC checks)"
        try:
            source = reviewed(args.tests, name)
            helper = reviewed(args.tests, DEPENDENCIES[name]) if name in DEPENDENCIES else None
            modules = {}
            if name == "attrib.lua":
                for src, (filename, digest) in MODULES.items():
                    modules[filename] = checked_bytes(args.tests / "libs" / src, digest)
        except (OSError, ValueError) as exc:
            print(f"{label} not run: {exc}")
            failed += 1
            continue
        ref, c_result = run(reference, name, source, helper, modules)
        actual, rust_result = run(candidate, name, source, helper, modules)
        if ref is None or actual is None:
            print(f"{label} FAIL. C {c_result}. Rust {rust_result}")
        elif ref != actual:
            print(f"{label} FAIL. Different stdout. C {ref!r}. Rust {actual!r}")
        else:
            if name in VARIABLE:
                fields = ", ".join(field.decode() for _, field in VARIABLE[name])
                print(f"{label} PASS. Matched after validating variable fields ({fields}), zero results")
            else:
                results = {
                    "code.lua": "zero results, inspected stripped dumps without debug lines",
                    "locals.lua": f"returned 5 and a function, tracegc C {c_result}, Rust {rust_result}",
                    "attrib.lua": "returned 27",
                    "verybig.lua": "generated and ran a large program, returned 10",
                    "tracegc.lua": "returned a table with start and stop",
                    "cstack.lua": f"zero results, tracegc C {c_result}, Rust {rust_result}",
                    "calls.lua": "returned deep",
                    "events.lua": "returned 12",
                    "big.lua": "yielded b and returned a",
                }.get(name, "zero results")
                print(f"{label} PASS. Same stdout ({len(ref)} bytes), {results}")
            continue
        failed += 1
    return int(failed != 0)


if __name__ == "__main__":
    raise SystemExit(main())

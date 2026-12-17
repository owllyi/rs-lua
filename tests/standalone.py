"""Run stock Lua 5.5.1 main.lua, files.lua or all.lua on Linux, without portable or soft flags.

Each interpreter gets a private working directory. Both POSIX runtimes
also use mkstemp under /tmp for os.tmpname; the script removes its own
names. By default no private T is installed. Use --nonblock with files.lua
to enable its original short-write test and real child receiver.
"""
import os
from pathlib import Path
import resource
import signal
import stat
import subprocess
import sys
import tempfile
import time

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "tools"))
import official


def limits():
    # CI launchers can ignore SIGHUP. Restore normal shell signal semantics.
    signal.signal(signal.SIGHUP, signal.SIG_DFL)
    signal.pthread_sigmask(signal.SIG_UNBLOCK, {signal.SIGHUP})
    for key, maximum in ((resource.RLIMIT_CORE, 0), (resource.RLIMIT_CPU, 150),
                         (resource.RLIMIT_AS, 1 << 30), (resource.RLIMIT_FSIZE, 8 << 20)):
        hard = resource.getrlimit(key)[1]
        cap = maximum if hard == resource.RLIM_INFINITY else min(maximum, hard)
        resource.setrlimit(key, (cap, cap))


def allow_enosys(data):
    # Only in a temporary copy of the pinned suite. Preserve line numbers.
    lines = data.splitlines(keepends=True)
    original = b"    assert(x == x1 and y == y1 and z == z1)"
    if lines[809] != original + b"\n":
        raise RuntimeError("unexpected files.lua:810")
    lines[809] = (
        b'    if x == nil and x1 == nil and z1 == 38 and '
        b'y1 == "Function not implemented" and v[2] ~= "ok" then '
        b'io.stderr:write("SKIP810 ", v[1], "\\n") else ' + original + b' end\n'
    )
    return b"".join(lines)


def ordered_interrupts(data):
    # The shell and child originally write to the same pipe concurrently.
    # Emit the PID from a subshell that then execs Lua with that exact PID.
    original = b"""string.format('%s -e "%s" & echo $!', progname, luaprg)"""
    ordered = b"""string.format([[sh -c 'echo $$; exec "$@"' sh %s -e "%s" & wait]], progname, luaprg)"""
    if data.count(original) != 1:
        raise ValueError("unexpected main.lua launcher")
    return data.replace(original, ordered)


def build_nonblock(root, suite):
    # The only private helper needed for files.lua, compiled directly
    # from the pinned upstream source. Keep the real popen receiver.
    import official_api
    c = official_api.reviewed(suite / "ltests/ltests.c", official_api.DRIVER_SHA)
    host = """#define _POSIX_C_SOURCE 200809L
#include "lauxlib.h"
#define cast(t,e) ((t)(e))
""" + "".join(c[2151:2162]) + """
int luaopen_T(lua_State *L) {
  lua_newtable(L);
  lua_pushcfunction(L, nonblock);
  lua_setfield(L, -2, "nonblock");
  return 1;
}
"""
    subprocess.run(["cc", "-std=c11", "-Wall", "-Wextra", "-Werror", "-fPIC",
                    "-shared", "-I", official.ROOT / "src/c_api/include", "-x", "c", "-",
                    "-o", root / "T.so"], input=host.encode("ascii"), check=True)


def run(binary, suite, script, skips, ordered=False, nonblock=False, debug_main=False, private_all=False):
    # Line 48 expects opening /a/b/c/d for writing to fail.
    if os.path.lexists("/a"):
        raise RuntimeError("files.lua requires /a to be absent")
    for name, minor in (("null", 3), ("full", 7)):
        device = Path("/dev", name).lstat()
        if not stat.S_ISCHR(device.st_mode) or device.st_rdev != os.makedev(1, minor):
            raise RuntimeError(f"unexpected /dev/{name}")
    with tempfile.TemporaryDirectory() as tmp:
        root = Path(tmp)
        for line in Path(__file__).with_name("lua551.sha256").read_text().splitlines():
            digest, name = line.split()
            data = official.checked_bytes(suite / name, digest)
            if ordered and name == "main.lua":
                data = ordered_interrupts(data)
            if skips is not None and name == "files.lua":
                data = allow_enosys(data)
            (root / name).write_bytes(data)
        modules = {name: official.checked_bytes(suite / "libs" / src, digest)
                   for src, (name, digest) in official.MODULES.items()}
        official.build_modules(root, modules)
        # Match the unversioned name supplied by libreadline-dev.
        libdir = root / "readline"
        libdir.mkdir()
        library = Path("/lib/x86_64-linux-gnu/libreadline.so.8")
        (libdir / "libreadline.so").symlink_to(library.resolve(strict=True))
        (root / "lua").symlink_to(binary.resolve(strict=True))
        command = ["./lua", "-E"]
        path = "/usr/bin:/bin"
        if private_all:
            assert script == "all.lua" and not (ordered or nonblock) and skips is None
            path = f"{root}:{path}"
        if nonblock:
            build_nonblock(root, suite)
            # Resolve the literal "lua" child command to this interpreter.
            path = f"{root}:{path}"
            command.append("-lT")
        with subprocess.Popen(
            [*command, script], cwd=root, start_new_session=True,
            env={"PATH": path, "LC_ALL": "C", "TZ": "UTC0", "LD_LIBRARY_PATH": str(libdir)},
            stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.STDOUT,
            preexec_fn=limits,
        ) as proc:
            try:
                # Empty, non-seekable stdin for the seek failure at line 87.
                # main.lua can leave a background interrupt probe holding
                # stderr open after the interpreter has already failed.
                deadline = time.monotonic() + 180
                while True:
                    try:
                        output, _ = proc.communicate(b"", timeout=2)
                        break
                    except subprocess.TimeoutExpired:
                        if proc.poll() is not None:
                            try:
                                os.killpg(proc.pid, signal.SIGKILL)
                            except ProcessLookupError:
                                pass
                            output, _ = proc.communicate(timeout=5)
                            sys.stderr.buffer.write(output[-2000:])
                            print("background child retained output after interpreter exit",
                                  file=sys.stderr)
                            return False
                        if time.monotonic() >= deadline:
                            raise
            except BaseException:
                try:
                    os.killpg(proc.pid, signal.SIGKILL)
                except ProcessLookupError:
                    pass
                proc.communicate()
                raise
        if skips is not None:
            skips.extend(line.split(b"SKIP810 ", 1)[1] for line in output.splitlines()
                         if b"SKIP810 " in line)
            print(binary, "files.lua:810 ENOSYS exceptions", len(skips), skips)
        if script != "files.lua":
            marker = b"final OK !!!" if script == "all.lua" else b"OK"
            state_test = b"testing 'not enough memory' to create a state"
            if (proc.returncode or marker not in output.splitlines()
                    or (debug_main and state_test not in output.splitlines())):
                sys.stderr.buffer.write(output[-2000:])
                return False
            if private_all:
                # tracegc prints progress dots to stderr without a newline.
                lines = [line.lstrip(b".") for line in output.splitlines()]
                expected = ("main gc db calls tpack attrib gengc locals constructs code big "
                            "cstack nextvar pm utf8 api memerr events vararg closure coroutine "
                            "goto errors math sort bitwise verybig files").split()
                files = [line for line in lines if line.startswith(b"***** FILE ")]
                if (files != [f"***** FILE '{name}.lua'*****".encode() for name in expected]
                        or b"testing strings and string library" not in lines
                        or b"testing scanner" not in lines
                        or b"tests not performed" in output
                        or not (root / "time-debug.txt").is_file()
                        or b"testing failed write" not in lines
                        or b"testing C API" not in lines
                        or b"testing memory-allocation errors" not in lines
                        or b"testing stack issues when calling finalizers" not in lines
                        or b">>> closing state <<<" not in lines
                        or state_test not in lines
                        or b"testing code generation and optimizations" not in lines
                        or b"testing stop-the-world collection" not in lines
                        or b"testC not active" in output):
                    sys.stderr.buffer.write(output[-2000:])
                    return False
            return True
        lines = output.splitlines()
        required = (b"testing i/o", b"testing flush", b"testing large files (> BUFSIZ)",
                    b"testing popen/pclose and execute", b"(done)", b"testing date/time")
        if nonblock:
            required += (b"testing failed write",)
        if (proc.returncode or not all(marker in lines for marker in required)
                or not lines or lines[-1] != b"Lua 5.5" or b"test done on " not in output):
            sys.stderr.buffer.write(output[-2000:])
            return False
        return True


if __name__ == "__main__":
    nonblock = "--nonblock" in sys.argv[5:]
    if nonblock:
        sys.argv.remove("--nonblock")
        if sys.argv[2] != "files.lua" or "--allow-enosys" in sys.argv[5:]:
            raise SystemExit("--nonblock requires files.lua without exceptions")
    ordered = "--ordered-interrupts" in sys.argv[5:]
    if ordered:
        sys.argv.remove("--ordered-interrupts")
        print("main.lua: PID-first launcher (temporary copy)")
    relaxed = sys.argv[-1] == "--allow-enosys"
    if relaxed:
        sys.argv.pop()
    if len(sys.argv) != 5 or sys.argv[2] not in ("main.lua", "files.lua", "all.lua"):
        raise SystemExit("usage: standalone.py TESTS SCRIPT OFFICIAL CANDIDATE [--allow-enosys] [--ordered-interrupts] [--nonblock]")
    failed = False
    reference = None
    for exe in sys.argv[3:]:
        skips = [] if relaxed else None
        ok = run(Path(exe), Path(sys.argv[1]), sys.argv[2], skips, ordered, nonblock)
        if reference is not None and skips != reference:
            print("ENOSYS exceptions differ", file=sys.stderr)
            ok = False
        reference = skips
        print(exe, sys.argv[2], "PASS" if ok else "FAIL", flush=True)
        failed |= not ok
    raise SystemExit(int(failed))

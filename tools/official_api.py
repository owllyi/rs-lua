"""Compare reviewed C API excerpts from Lua 5.5.1, never the full suite.

Build the release c-api static library first. Then run
python3 tools/official_api.py "$LUA_SRC" "$LUA_TESTS" [--supplement | --states | --panic | --allocator | --memerr | --stored-warnings | --table-layout LIB | --private LIB | --whole-memerr LIB | --whole-api LIB] [part ...]
Both sides use the same generated driver. Modes taking LIB require stack-probe.
The supplemental cases cover public API checks omitted without testC.
"""
import argparse
from collections import Counter
import fcntl
import os
import hashlib
import json
from pathlib import Path
import re
import resource
import subprocess
import tempfile

ROOT = Path(__file__).resolve().parents[1]
TARGET = ROOT / "target"
API_SHA = "1601abc0d700cba2240c123afd513c2bb638e378b7cf11470edbbac8291efce0"
DRIVER_SHA = "62a7015b036d366addd131e4f046f38557d66b8f48aae120e8aad992f3d90199"
HEADER_SHA = "6d2e3db39c58bdadc3a0aaf3ded12873e0b56ad898ce11a872717da72efb4829"

# All ranges are inclusive and run with the original lines 1-26. Keep
# entire cases and their assertions. This first group excludes ltests
# warnings (115-122), panic and overflow (412-488). Stack
# shrinking (515-522) is bounded by subprocess limits. This group omits
# private memory checks (727-742), GC colors and their dependents
# (811-833), other states (1132-1183) and resource failures (1302-1348).
PARTS = {
    "million-stack": (484, 485),
    "stack": (28, 112),
    "calls": (125, 179),
    "arithmetic": (182, 232),
    "compare": (235, 279),
    "length": (281, 326),
    "types": (330, 409),
    "bulk": (492, 522),
    "load": (525, 542),
    "fixed": (554, 597),
    "tables": (612, 723),
    "upvalues": (745, 769),
    "uservalues": (773, 808),
    "finalizers": (836, 1039),
    "equal": (1041, 1065),
    "hooks": (1071, 1092),
    "gc-errors": (1095, 1117),
    "lightuserdata": (1119, 1128),
    "close": (1185, 1299),
    "auxlib": (1352, 1413),
}

# These implementation-specific assertions are run and counted normally.
# A mismatch always fails, even when the public behavior agrees.
LAYOUT = {
    "stack": "38-41 native double alignment",
    "fixed": "568 dump size, 580 retained allocation strictly below 400 bytes",
    "finalizers": "913-943 allocation thresholds, 997-1005 reference free list",
}

# Review these separately from the whole-file runner. Its non-testC runs
# cannot cover the same branches. No user directories enter require's paths.
INPUTS = {
    "attrib.lua": "dd2eb13be29628ac0268cddfafdc6a816edcba6552ae15e8637afc6a79742e52",
    "sort.lua": "283f72b600acda62016689c92a694f2b91c1fc49dbcba377a9a5ed78b2784dc3",
    "main.lua": "844d13f96bdbf03a554b8b466fdf21aeac2bcddb907ad2b971814c994898d457",
    "files.lua": "fe0469dd776f79ae0ffb8a09a011c379b290539d2cb6bc4afc0f22c597792b86",
    "api.lua": API_SHA,
    "coroutine.lua": "d38f7fa8570abb09154d9bf0d8cea34fee08953f0880f3e9c5a641a826c6dfc9",
    "errors.lua": "57bb9cc9e622b16646f5aec072e4f9295a2401b886e98ad4af21f4bd5b19f53d",
    "locals.lua": "56b5126c40f48bb1a701f041af28cd72a3a7d50b3db9b05da5659f2485f740c1",
    "strings.lua": "29ae5d36a220f6afcb865e094806fa70c9a05effc35bb83ace0e0bf647097fa6",
    "events.lua": "90449c1607a12a7c1841123a68237e0d23b7d6e109b8c445937fcd99306897c9",
    "nextvar.lua": "a49a917beb9e5c000d60baed697cefcdcb4ca985bba27b71d587cff8776b5029",
    "gc.lua": "e1768dd5a40921af0e5d24b1d61c9fd4727c45716e28bf167246a45e38735a99",
    "memerr.lua": "02cc2a754e688bdfcbf507e009d899c4d367f27ced45094b68fdf208a6912491",
}

# Each list ends in a complete reviewed case. Earlier ranges are its
# unmodified dependencies (e.g. checkmessage, eqtab or func2close).
# The warning test observes the five public callbacks without installing
# the private ltests warnf, which can terminate the process.
LOCAL_HEADER = b"testing local variables and environments\n"
SUPPLEMENT = {
    "short-write": ("files.lua", [(721, 726), (733, 743), (745, 745)], b"4100\n"),
    "unprotected-overflow": ("api.lua", [(547, 551), (600, 608)],
                             b"testing stack overflow in unprotected thread\n"),
    "warnings": ("api.lua", [(115, 122)],
                 b"1[#This should be a]\n1[ single ]\n0[warning]\n1[#This should be ]\n0[another one]\n"),
    "co-count": ("coroutine.lua", [(6, 6), (595, 627)], b"testing yields inside hooks\n"),
    "co-results": ("coroutine.lua", [(629, 649)], b""),
    "co-lines": ("coroutine.lua", [(6, 6), (651, 712)], b""),
    "co-debug": ("coroutine.lua", [(6, 6), (714, 723)], b""),
    "co-reuse": ("coroutine.lua", [(726, 776)], b"testing coroutine API\n"),
    "co-continue": ("coroutine.lua", [(8, 8), (24, 30), (144, 146), (1053, 1261)],
                    b"testing coroutine API\n"),
    "argerror": ("errors.lua", [(19, 31), (108, 144)], b""),
    "tolstring": ("errors.lua", [(283, 297)], b""),
    "close-move": ("locals.lua", [(4, 8), (668, 687)], LOCAL_HEADER),
    "close-return": ("locals.lua", [(4, 8), (237, 244), (624, 629), (793, 825)], LOCAL_HEADER),
    "close-yield": ("locals.lua", [(4, 8), (237, 244), (1108, 1179)],
                    LOCAL_HEADER + b"to-be-closed variables x coroutines in C\n"),
    "pushfstring": ("strings.lua", [(6, 6), (469, 528)], b"testing 'pushfstring'\n"),
    "external": ("strings.lua", [(6, 6), (530, 560)], b"testing external strings\n"),
    "equality": ("events.lua", [(6, 6), (328, 354)], b""),
    "table-userdata": ("nextvar.lua", [(4, 11), (664, 698)], b"testing tables, next, and for\n"),
    "gc-userdata": ("gc.lua", [(4, 12), (400, 437)], b"testing incremental garbage collection\n"),
}

# Only these original ltests.c branches are compiled. In particular the
# abort sentinel at api.lua:1235 has no implementation. Reaching that
# token is an unconditional failure, even if Lua catches the error.
OPS = set("""
    absindex append arith call checkstack compare concat copy func2num
    getfield getglobal gettable gettop gsub insert iscfunction isfunction
    isnil isnull isnumber isstring istable isuserdata len Llen loadstring
    newmetatable newtable next objsize pcall pop pushbool pushcclosure
    pushint pushnil pushnum pushstatus pushstring pushvalue rawget rawgeti
    rawgetp rawset rawseti rawsetp remove replace return rotate seti
    setglobal sethook setmetatable settable settop testudata error tobool
    tocfunction tonumber topointer tostring toclose closeslot
""".split())
HELPERS = set("""d2s s2d newuserdata pushuserdata udataval ref getref unref
                 upvalue testC makeCfunc sethook""".split())
EXTRA_OPS = set("""warningC warning yield yieldk callk pcallk newthread xmove resume
                   pushupvalueindex traceback argerror Ltolstring
                   pushfstringI pushfstringP pushfstringS""".split())
EXTRA_HELPERS = {"nonblock", "resume", "externKstr", "externstr"}

# Fixed additional api.lua excerpts. "load-errors" reads only the empty
# sandbox directory and a missing relative file. All modules requested by
# "preload" are built in, and io.read is inspected rather than called.
# The test-only allocator shares the official counter across states. No
# private Lua state layout or internal heap walk (741) is assumed.
# "chain" tests the public long-chain traversal
# only. Lines 780 and 816 create its original root and user value without
# depending on the separate internal GC state and color checks.
STATES = {
    "stack-errors": [(481, 483)],
    "load-errors": [(537, 541), (543, 544)],
    "cells": [(730, 740)],
    "chain": [(780, 780), (816, 816), (822, 833)],
    "preload": [(1132, 1169)],
    "state-write": [(1172, 1181)],
    # 4 MiB makes 500000 slots fail without assuming the debug stack limit.
    "stack-denied": [(1302, 1311)],
    "close-limit": [(1313, 1318)],
}
# The independent state preloads only the built-in coroutine module.
# Both resumes are protected by lua_resume and return through the API.
OTHER_STATES = {
    "co-main": ("coroutine.lua", [(779, 818)], b""),
}
STATE_OPS = {"rawcheckstack", "loadfile", "newthread", "isyieldable", "resume"}
STATE_HELPERS = {"newstate", "closestate", "doremote", "loadlib", "alloccount"}

# The stock C checkpanic installs its own panicback and setjmp in a fresh
# child state. The recursion probe runs with separate process limits. Both sides of
# each panic jump are C frames. No guard from another thread is used.
PANIC = {
    "panic-recursion": [(448, 456)],
    "panic-error": [(414, 415)],
    "panic-status": [(417, 419)],
    "panic-stack": [(421, 426)],
    "panic-arg": [(428, 430)],
    "panic-memory": [(433, 446)],
    "panic-close": [(458, 472)],
}
PANIC_OPS = {"threadstatus", "alloccount"}
PREFLIGHT = "panic-close-preflight"

# The byte and object limits belong to ltests.c's public lua_Alloc.
# The processes remain capped even when a test restores T.totalmem(0).
# The ALLOCATOR group excludes the open-ended search loops at 53-104
# and all filesystem tests. Its generated chunks only increment G and
# collect garbage on 20 nested, protected stacks.
ALLOCATOR = {
    "insert-retry": ("locals.lua", [(129, 146)], b""),
    "weak-newindex": ("events.lua", [(382, 391)], b""),
    "close-oom": ("locals.lua", [(4, 8), (235, 244), (690, 743)], LOCAL_HEADER),
    "upper-buffer": ("locals.lua", [(4, 8), (745, 754)], LOCAL_HEADER),
    "concat-buffer": ("locals.lua", [(4, 8), (756, 790)], LOCAL_HEADER + b"+\n"),
    "memory-message": ("errors.lua", [(96, 106)], b"testing memory error message\n"),
    "object-counts": ("gc.lua", [(4, 12), (633, 650)],
                      b"testing incremental garbage collection\nemergency collections\n"),
    "block-size": ("memerr.lua", [(5, 8), (23, 23), (37, 42)], b""),
    "nested-stacks": ("memerr.lua", [(157, 172)], b""),
    "userdata-panic": ("memerr.lua", [(23, 23), (26, 29)], b""),
}
ALLOCATOR_OPS = {"newuserdata"}
ALLOCATOR_HELPERS = {"totalmem", "doonnewstack", "allocfailnext"}


# Unmodified allocator searches. Each excerpt runs in its own capped
# process. Allocation thresholds are implementation-specific, but they
# determine the exact number and order of driver events on each side.
SEARCH = {
    "function call": (107, 108),
    "state creation": (110, 114),
    "empty-table creation": (116, 118),
    "string creation": (120, 122),
    "coroutine creation": (124, 126),
    "vararg table": (128, 139),
    "to-be-closed variables": (141, 151),
    "running code on new thread": (174, 176),
    "creating external strings": (179, 184),
    "loadstring": (189, 191),
    "dofile": (202, 213),
    "file creation": (232, 239),
    "gsub": (218, 221),
    "dump/undump": (223, 230),
    "table creation": (241, 245),
    "constructors": (247, 250),
    "closure creation": (252, 259),
    "using coroutines": (261, 268),
    "auxiliary buffer": (270, 276),
    "growing stack": (278, 283),
}
MEMERR = {
    label.replace(" ", "-").replace("/", "-"): (
        "memerr.lua", [(5, 8), (18, 23), (37, 104)] +
        ([(194, 200)] if label in ("dump/undump", "dofile") else []) + [span], label
    ) for label, span in SEARCH.items()
}


# Private layout diagnostics intentionally assert stock physical capacities.
# The open-addressed Rust hash table can require additional empty slots.
TABLE_LAYOUT = {
    "math-capacity": [(159, 164)],
    "constructor-sizes": [(167, 195)],
    "open-list": [(168, 169), (198, 208)],
    "dynamic-tables": [(212, 229)],
    "reshape": [(236, 264)],
    "reverse-fill": [(267, 272)],
    "delete-rehash": [(236, 245), (288, 304)],
    "vararg-sizes": [(308, 319)],
}
TABLE_LAYOUT = {k: ("nextvar.lua", [(27, 43), (151, 156), *spans], b"")
                for k, spans in TABLE_LAYOUT.items()}
TABLE_LAYOUT["table-create"] = ("sort.lua", [(10, 42)], b"testing 'table.create'\n")


PRIVATE = {
    "gc-deferred": ("gc.lua", [(711, 749)], b"testing stack issues when calling finalizers\n"),
    "sparse-array": ("nextvar.lua", [(36, 43), (151, 156), (275, 285)], b""),
    "external-hash": ("attrib.lua", [(81, 96), (335, 352)], b"testing external strings\n"),
    "gc-capacity": ("api.lua", [(1, 26), (1320, 1348)], b"testing C API\n"),
    "gc-barrier": ("api.lua", [(1, 26), (780, 780), (812, 820)], b"testing C API\n"),
    "finalizers-under-pressure": ("memerr.lua", [(5, 8), (18, 23), (37, 104), (286, 302)], "finalizers"),
}


STORED = {
    "warn-main": ("main.lua", [(525, 534)], b""),
    "warn-order": ("gc.lua", [(362, 395)], b""),
    "warn-collect": ("gc.lua", [(482, 489)], b""),
    "warn-close": ("gc.lua", [(654, 668), (671, 693)], b">>> closing state <<<\n\n"),
}


WHOLE = "whole-memerr-with-private"
WHOLE_API = "api-full-with-private"
API_OUTPUT = (
    b"testing C API\ntesting panic function\ntesting stack overflow\n+\n"
    b"testing load of binaries in fixed buffers\ntesting stack overflow in unprotected thread\n"
    b"+\n+\n+\ntesting to-be-closed variables\n+\nOK\n"
)
LDO_SHA = "6dd1265ccbc686073580a49de19e7fb5af80133d5decee104fc012dbfaaab3b8"


def reviewed(path, expected):
    data = path.read_bytes()
    if hashlib.sha256(data).hexdigest() != expected:
        raise ValueError(f"{path.name} differs from reviewed Lua 5.5.1 input")
    # strings.lua contains ISO-8859-1 outside the selected ranges.
    return [""] + [line.decode("latin1") for line in data.splitlines(keepends=True)]


def driver(c, extra=False, header=None, panic=False, allocator=False, memerr=False, private=False, full_api=False):
    """Select public-API bodies verbatim. Add observations only at entry
    to each exposed helper and after decoding each instruction name.
    """
    ops = OPS | EXTRA_OPS if extra else OPS
    helpers = HELPERS | EXTRA_HELPERS if extra else HELPERS
    if header:
        ops = ops | STATE_OPS
        helpers = helpers | STATE_HELPERS
    if panic:
        ops = ops | PANIC_OPS
        helpers = helpers | {"checkpanic"}
    if allocator:
        ops = ops | ALLOCATOR_OPS
        helpers = helpers | ALLOCATOR_HELPERS
    if memerr:
        helpers = helpers | {"externstr"}
    registry = {}
    entries = []
    for i in range(2169, 2221):
        m = re.fullmatch(r'  \{"(\w+)", (\w+)\},\n', c[i])
        if m and m[1] in helpers:
            registry[m[2]] = m[1]
            entries.append(i)
    if set(registry.values()) != helpers:
        raise ValueError("incomplete ltests registration")

    def take(a, b):
        yield f'#line {a} "ltests/ltests.c"\n'
        for i in range(a, b + 1):
            yield c[i]
            m = re.fullmatch(r'static int (\w+) \(lua_State \*L\) \{\n', c[i])
            if m and m[1] in registry:
                yield f'  observe("T.{registry[m[1]]}");\n'
                yield f'#line {i+1} "ltests/ltests.c"\n'

    yield from take(1, 5)           # copyright notice
    if header:
        yield '#define TEST_STATES 1\n'
        # Stock release builds use the default lock macros in lapi.h.
        # The test allocator's private record belongs to the host only.
        yield '#define lua_lock(L) ((void)0)\n#define lua_unlock(L) ((void)0)\n'
        yield '#line 53 "ltests/ltests.h"\n'
        yield from header[53:62]
        yield from take(165, 270)     # allocator, guards and live ledger
        yield from take(65, 156)      # original panic and warning callbacks
        yield from take(949, 955)     # alloc_count
        yield 'int luaB_opentests(lua_State *L);\n'
        yield from take(1338, 1401)   # state, selected libraries, protected code
    if panic:
        yield '#include <setjmp.h>\n#define cast_uint(e) cast(unsigned int,e)\n'
        yield from take(50, 50)       # forward declaration of runC
        yield from take(1411, 1453)   # original checkpanic, including the jump target
    if allocator:
        # For valid type indices, lua_typename returns ttypename(t)
        # directly (Lua 5.5.1, lapi.c:288-292).
        yield '#define ttypename(i) lua_typename(L, (i))\n'
        yield from take(922, 946)     # original debug allocator query and limits
        yield from take(958, 962)     # one-shot failure in the debug allocator
        yield '#undef ttypename\n'
        yield from take(1301, 1310)   # protected call on a new thread
    yield from take(1223, 1298)     # refs, upvalues, userdata
    yield from take(1313, 1323)     # alignment checks
    if extra:
        yield from take(2151, 2161)  # POSIX nonblocking stream helper
        yield from take(1456, 1485)  # external strings
    elif memerr:
        yield from take(1469, 1485)  # externstr
    yield from take(1496, 1605 if extra else 1604)
    yield from take(1607, 1622)     # runC
    yield '    if (*inst) observe(inst);\n'
    yield from take(1623, 1623)
    starts = {}
    for i in range(1624, 2017):
        m = re.fullmatch(r'    else if EQ\("(\w+)"\) \{\n', c[i])
        if m:
            starts[i] = m[1]
    if ops - set(starts.values()):
        raise ValueError("missing reviewed instruction")
    for begin, end in zip(starts, [*starts, 2017][1:]):
        if starts[begin] in ops:
            yield from take(begin, end - 1)
    yield from take(2017, 2025)     # unknown instruction error, testC
    if header:
        yield from take(2026, 2033 if extra else 2029)  # reviewed handles from T.newstate
        yield from take(2034, 2037)
    else:
        if extra:
            yield "  if (lua_isthread(L, 1)) {\n"
            yield from take(2031, 2034)
        yield from take(2035, 2037 if extra else 2036)
    yield from take(2038, 2044)     # invoke runC, Cfunc
    # Also retain Cfunck and coresume in the supplemental host.
    yield from take(2047 if extra else 2056, 2143 if extra else 2126)
    if private:
        probes = ("querystr", "stacklevel", "gcstate", "gccolor", "resetCI", "reallocstack", "trick", "querytab", "hash")
        if full_api:
            probes = (*probes, "checkmemory")
        for h in probes:
            yield f'int api_{h}(lua_State *L);\n'
            yield f'static int probe_{h}(lua_State *L) {{ observe("T.{h}"); '
            if h == "reallocstack":
                yield 'int n = api_reallocstack(L); observe("resized"); return n; }\n'
            else:
                yield f'return api_{h}(L); }}\n'
    yield from take(2168, 2168)     # tests_funcs
    if private:
        for h in probes:
            yield f'  {{"{h}", probe_{h}}},\n'
    for i in entries:
        yield from take(i, i)
    yield from take(2221, 2222)
    if header:
        yield from take(2225, 2244)  # child T registration and ledger check


def generate(work, tests, cases):
    c = reviewed(tests / "ltests/ltests.c", DRIVER_SHA)
    memerr = WHOLE in cases or "finalizers-under-pressure" in cases or bool(cases.keys() & MEMERR.keys())
    allocator = memerr or bool(cases.keys() & ALLOCATOR.keys())
    full_api = WHOLE_API in cases
    panic = full_api or WHOLE in cases or "userdata-panic" in cases or bool(cases.keys() & PANIC.keys())
    private = full_api or WHOLE in cases or bool(cases.keys() & (PRIVATE.keys() | TABLE_LAYOUT.keys()))
    stored = bool(cases.keys() & STORED.keys())
    state = stored or private or allocator or panic or bool(cases.keys() & (STATES.keys() | OTHER_STATES.keys()))
    header = reviewed(tests / "ltests/ltests.h", HEADER_SHA) if state else None
    sources = {}
    with (work / "api-driver.inc").open("w", encoding="ascii") as out:
        if stored:
            out.write("#define STORED_WARNINGS 1\n")
        extra = full_api or bool(cases.keys() & SUPPLEMENT.keys())
        out.writelines(driver(c, extra, header, panic, allocator, memerr, private, full_api))
        out.write('static const struct script scripts[] = {\n')
        for name, (file, spans, _) in cases.items():
            if file not in sources:
                sources[file] = reviewed(tests / file, INPUTS[file])
            lua = sources[file]
            # Preserve the original line numbers in diagnostics and hooks.
            lines = ["\n"] * len(lua)
            for first, last in spans:
                lines[first:last + 1] = lua[first:last + 1]
            if name == "short-write":
                # Substitute a deterministic FIFO for the external Lua receiver.
                lines[732] = "local f = assert(io.open('sink', 'w'))\n"
                lines[744] = "print(count)\n"
            text = "".join(lines[1:spans[-1][1] + 1])
            if not text.isascii() or "\0" in text:
                raise ValueError("only reviewed ASCII slices can be embedded")
            out.write(f'  {{"{name}", "@{file}", {json.dumps(text)}}},\n')
            if name in ("panic-close", WHOLE_API):
                # A missing Y would make concat throw inside panicback.
                # First inspect Y without concatenating, in a separate
                # process. This extra probe never counts as a suite case.
                setup = "".join(lua[460:468])
                probe = f'assert(T.checkpanic([[{setup}]], "getglobal Y") == "ho")'
                out.write(f'  {{"{PREFLIGHT}", "@preflight", {json.dumps(probe)}}},\n')
        out.write("};\n")


def build(work, name, include, library, *extra):
    host = work / name
    subprocess.run(["cc", "-std=c11", "-Wall", "-Wextra", "-Werror", "-O2",
                    "-fno-strict-aliasing", "-I", work, "-I", include,
                    ROOT / "tests/c/official_api.c", *extra, library, "-Wl,--export-dynamic",
                    "-ldl", "-lm", "-lpthread", "-o", host], check=True)
    return host


def limits(file_bytes=0):
    for kind, cap in ((resource.RLIMIT_AS, 256 << 20), (resource.RLIMIT_CPU, 8),
                      (resource.RLIMIT_CORE, 0), (resource.RLIMIT_FSIZE, file_bytes)):
        cap = min(x for x in (cap, *resource.getrlimit(kind)) if x != resource.RLIM_INFINITY)
        resource.setrlimit(kind, (cap, cap))


def check_search(label, output, trace):
    # Check both original print lines against the full, ordered trace.
    # Lines 68 and 93 increase byte/count limits by seven and one.
    labels = [label]
    if label == "vararg table":
        labels.append("optimized vararg table")
    wanted = ["T.newuserdata", "T.alloccount", "T.alloccount"]
    whole = label == WHOLE
    if whole:
        header = b"testing memory-allocation errors\n"
        if not output.startswith(header) or not output.endswith(b"Ok\n"):
            return None, "missing memerr.lua start or end"
        output = output[len(header):-3]
        labels = sorted(SEARCH, key=SEARCH.get) + ["finalizers"]
        labels.insert(labels.index("vararg table") + 1, "optimized vararg table")
        wanted[:0] = ["T.totalmem", "T.totalmem", "T.checkpanic", "newuserdata", "T.totalmem"]
    thresholds = []
    resized = 0
    for task in labels:
        if whole and task == "running code on new thread":
            # Original lines 157-172 between two budget searches.
            wanted.extend(["T.testC", "rawgeti", "return"] + ["T.doonnewstack"] * 20)
        title = re.escape(task.encode("ascii"))
        match = re.match(rb"minimum allocations for " + title + rb": ([0-9]{1,5}) allocations\n"
                         rb"minimum memory for " + title + rb": ([0-9]{1,6}) bytes\n", output)
        if not match:
            return None, f"missing thresholds for {task}"
        output = output[match.end():]
        count, size = map(int, match.groups())
        if size % 7 or (count + size // 7 + 2) * 6 > len(trace):
            return None, "invalid search step or incomplete trace"
        thresholds.append(f"{count} allocations / {size} bytes")
        helper = {"state creation": ["T.newstate"],
                  "creating external strings": ["T.externstr"],
                  "running code on new thread": ["T.doonnewstack"]}.get(task, [])
        for limit, last in (("T.alloccount", count), ("T.totalmem", size // 7)):
            if limit == "T.totalmem":
                wanted.append(limit)  # initial heap size
            for step in range(last + 1):
                wanted.extend([limit, "T.testC", "pcall", *helper])
                if task == "finalizers":
                    # A failed trial can stop after any prefix. Count advances
                    # after a successful resize even if stderr:write then fails.
                    stages = ["T.resetCI", "T.reallocstack", "resized", str(resized + 1), "T.trick"]
                    for event in stages:
                        if len(wanted) >= len(trace) or trace[len(wanted)] != event:
                            if step == last:
                                return None, f"missing {event} in final {limit} trial"
                            break
                        wanted.append(event)
                        if event == "resized":
                            resized += 1
                if task == "state creation" and step == last:
                    wanted.append("T.closestate")
                wanted.extend(["pushstatus", "return", limit])
    if output or trace != wanted:
        return None, f"unexpected output or driver events ({len(trace)} vs {len(wanted)})"
    if whole or label == "finalizers":
        # The observed resize completions and Lua's stderr counters were
        # validated above. Count only dispatches and helper entries.
        trace = [e for e in trace if e != "resized" and not e.isdecimal()]
    if whole:
        return trace, f"{len(labels)} budget searches"
    return trace, ", ".join(thresholds)


def run(host, name, expected, modules=None):
    if name in ("panic-close", WHOLE_API):
        ready, reason = run(host, PREFLIGHT, b"")
        if ready is None:
            return None, f"close preflight failed ({reason}), excerpt not run"
    allowed = OPS | EXTRA_OPS | {"T." + helper for helper in HELPERS | EXTRA_HELPERS}
    env = {"LC_ALL": "C", "LUA_PATH": "", "LUA_CPATH": "",
           "LUA_PATH_5_5": "", "LUA_CPATH_5_5": ""}
    panic = name in PANIC or name in (PREFLIGHT, "userdata-panic", WHOLE_API)
    if name == "gc-capacity":
        allowed.update({"T.querystr", "T.stacklevel"})
    if name == "gc-barrier":
        allowed.update({"T.gcstate", "T.gccolor"})
    if name in STORED:
        allowed.update({"warn.control", "warn.message"})
        env["MEMLIMIT"] = str(8 << 20)
    if name == "gc-deferred":
        allowed.update({"T.resetCI", "T.reallocstack", "resized"})
    if name == "sparse-array" or name in TABLE_LAYOUT:
        allowed.add("T.querytab")
    if name == "external-hash":
        allowed.add("T.hash")
    if (name == WHOLE or name in PRIVATE or name in TABLE_LAYOUT or name in STATES
            or name in OTHER_STATES or name in ALLOCATOR or name in MEMERR or panic):
        allowed.update(STATE_OPS | {"T." + h for h in STATE_HELPERS})
        env["MEMLIMIT"] = str((4 if name == "stack-denied" else 8) << 20)
    if panic:
        if name == WHOLE_API:
            allowed.update({"T.checkmemory", "T.querystr", "T.stacklevel", "T.gcstate", "T.gccolor"})
        if name in ("panic-recursion", WHOLE_API):
            env["MEMLIMIT"] = str(160 << 20)
        allowed.update(PANIC_OPS | {"T.checkpanic"})
    if name in ALLOCATOR or name in MEMERR:
        allowed.update(ALLOCATOR_OPS | {"T." + h for h in ALLOCATOR_HELPERS})
    with tempfile.TemporaryDirectory(dir=TARGET) as cwd:
        reader = None
        try:
            if name == "external-hash":
                import official
                official.build_modules(Path(cwd), modules)
            if name == "short-write":
                path = Path(cwd) / "sink"
                os.mkfifo(path, 0o600)
                reader = os.open(path, os.O_RDONLY | os.O_NONBLOCK)
                if fcntl.fcntl(reader, fcntl.F_SETPIPE_SZ, 8192) != 8192:
                    return None, "requires a 8192-byte Linux pipe"
            result = subprocess.run(
                [host, name], stdin=subprocess.DEVNULL,
                capture_output=True, timeout=12, cwd=cwd,
                preexec_fn=(lambda: limits(4096)) if name in ("dofile", WHOLE) else limits,
                env=env,
            )
            if reader is not None and result.returncode == 0:
                if os.read(reader, 8193) != b"a"*100 + b"abcd" + b"a"*4096:
                    return None, "actual bytes disagree with the partial write"
        except (OSError, subprocess.SubprocessError) as e:
            return None, str(e)
        finally:
            if reader is not None:
                os.close(reader)
    trace = result.stderr.decode(errors="backslashreplace").splitlines()
    if name == "million-stack":
        match = re.fullmatch(r"alternating=(\d+)", trace[-1] if trace else "")
        if not match or not 1999000 <= int(match[1]) <= 2000000:
            return None, "missing or premature stack overflow"
        allowed.add(trace[-1])  # compare the exact stop point across hosts
    if name in ("finalizers-under-pressure", WHOLE):
        if result.returncode:
            return None, f"exit {result.returncode}, {trace[-5:]!r}"
        return check_search(expected, result.stdout, trace)
    errors = [line for line in trace if line not in allowed]
    if name in TABLE_LAYOUT and (result.returncode or errors):
        return None, f"exit {result.returncode}, {errors[:4]!r}, stdout {result.stdout[-100:]!r}"
    if result.returncode or errors:
        return None, f"exit {result.returncode}, {errors[:4]!r}"
    if name in MEMERR:
        return check_search(expected, result.stdout, trace)
    if result.stdout != expected or not trace:
        return None, f"unexpected output {result.stdout!r} or empty driver trace"
    # checkpanic can return MEMERRMSG if state creation itself fails.
    # Verify the intended child instruction ran, not this early return.
    if name == WHOLE_API:
        if (trace.count("T.checkmemory") != 1 or trace.count("T.checkpanic") != 7
                or trace.count("T.testC") != 468 or trace.count("pushnil") < 67000):
            return None, "missing full API, heap, panic or stack iteration events"
    if name == "panic-recursion" and trace.count("call") != 2:
        return None, "recursive child did not run"
    if name == "userdata-panic" and trace.count("newuserdata") != 1:
        return None, "child did not reach the newuserdata instruction"
    # Each failed pcall must leave a traversable table. The original
    # assertions check that invariant after every attempt and all five
    # entries on success. Allocation counts depend on table layout.
    if name == "insert-retry":
        if set(trace) != {"T.alloccount"} or len(trace) < 4 or len(trace) % 2:
            return None, "expected at least one failure followed by success"
        return trace, f"{len(trace)//2} attempts"
    if name in STORED:
        control, message = "warn.control", "warn.message"
        wanted = {
            "warn-main": [control, message, message, message, control],
            "warn-order": [control, control, message, control],
            "warn-collect": [control, message, control],
            "warn-close": [control, message] * 10,
        }
        if trace != wanted[name]:
            return None, f"wrong sequence of stored warnings: {trace[:25]}"
    if name == "gc-deferred":
        if trace != ["T.resetCI", "T.alloccount", "T.alloccount",
                     "T.reallocstack", "resized", "T.alloccount", "T.alloccount"]:
            return None, "missing failed and retried finalizer checks"
        trace.remove("resized")
    if name == "sparse-array" and trace != ["T.querytab"] * 171:
        return None, "missing sparse array capacity checks"
    if name == "external-hash" and trace != ["T.hash"] * 12:
        return None, "missing hash comparisons"
    if name == "gc-capacity" and trace != [
        "T.newstate", "T.loadlib", "T.doremote", "T.querystr", "T.stacklevel",
        "T.alloccount", "T.alloccount", "T.stacklevel", "T.querystr", "T.closestate",
    ]:
        return None, "expected both capacity checks around zero-budget collection"
    if name == "gc-barrier" and trace != [
        "T.newuserdata", "T.gcstate", "T.gccolor", "T.gcstate",
    ]:
        return None, "expected marked userdata and completed GC cycle"
    if name == "weak-newindex" and trace.count("T.allocfailnext") != 1:
        return None, "expected one armed allocator failure"
    if name == "nested-stacks" and trace.count("T.doonnewstack") != 20:
        return None, "expected 20 nested protected calls"
    return trace, "OK"


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("src", type=Path, help="Lua 5.5.1 src with liblua.a")
    p.add_argument("tests", type=Path, help="Lua 5.5.1 test distribution")
    p.add_argument("--counts", action="store_true", help="print matched trace counts by name")
    group = p.add_mutually_exclusive_group()
    group.add_argument("--supplement", action="store_true",
                       help="run separate public testC branches instead of the 20 api.lua cases")
    group.add_argument("--states", action="store_true",
                       help="api.lua and coroutine.lua excerpts with the official test allocator")
    group.add_argument("--panic", action="store_true",
                       help="bounded checkpanic excerpts in separate child processes")
    group.add_argument("--allocator", action="store_true",
                       help="public allocator limits, close, collection and protected stacks")
    group.add_argument("--memerr", action="store_true",
                       help="bounded original memerr.lua allocator searches")
    group.add_argument("--stored-warnings", action="store_true",
                       help="private ltests warning storage in main.lua and gc.lua")
    group.add_argument("--table-layout", type=Path, metavar="LIB",
                       help="diagnose stock table sizes; mismatched physical capacities fail")
    group.add_argument("--private", type=Path, metavar="LIB",
                       help="GC, memory, table and external-string excerpts with a stack-probe static library")
    group.add_argument("--whole-api", type=Path, metavar="LIB",
                       help="complete unmodified api.lua using an api-probe static library")
    group.add_argument("--whole-memerr", type=Path, metavar="LIB",
                       help="complete unmodified memerr.lua using a stack-probe static library")
    p.add_argument("parts", nargs="*")
    args = p.parse_intermixed_args()
    banners = {"close": b"testing to-be-closed variables\n",
               "fixed": b"testing load of binaries in fixed buffers\n"}
    cases = SUPPLEMENT if args.supplement else {
        k: ("api.lua", [(1, 26), pair], b"testing C API\n" + banners.get(k, b""))
        for k, pair in PARTS.items()
    }
    if args.states or args.panic:
        selected = STATES if args.states else PANIC
        cases = {k: ("api.lua", [(1, 26), *v], b"testing C API\n") for k, v in selected.items()}
    if args.states:
        cases.update(OTHER_STATES)
    if args.allocator:
        cases = ALLOCATOR
    if args.memerr:
        cases = MEMERR
    if args.stored_warnings:
        cases = STORED
    if args.table_layout:
        cases = TABLE_LAYOUT
    if args.private:
        cases = PRIVATE
    if args.whole_memerr:
        cases = {WHOLE: ("memerr.lua", [(1, 309)], WHOLE)}
    if args.whole_api:
        cases = {WHOLE_API: ("api.lua", [(1, 1416)], API_OUTPUT)}
    if set(args.parts) - cases.keys():
        p.error("choose from " + ", ".join(cases))
    if len(args.parts) != len(set(args.parts)):
        p.error("select each excerpt at most once")
    parts = args.parts or list(cases)
    modules = None
    if "external-hash" in parts:
        import official
        name, digest = official.MODULES["lib22.c"]
        modules = {name: official.checked_bytes(args.tests / "libs/lib22.c", digest)}
    passed = 0
    events = Counter()
    TARGET.mkdir(exist_ok=True)
    with tempfile.TemporaryDirectory(dir=TARGET) as tmp:
        work = Path(tmp)
        generate(work, args.tests, {name: cases[name] for name in parts})
        library = args.private or args.whole_memerr or args.table_layout or args.whole_api
        probe = [ROOT / "tests/c/api_private.c"] if library else []
        ref_probe = ["-DREFERENCE_PRIVATE", *probe] if probe else []
        if args.whole_api:
            # Use upstream's heap verifier with active assertions. The test
            # stack limit in ltests.h:153 affects ldo.c alone. Link that
            # object ahead of the archive to replace its default ldo.o.
            code = reviewed(args.tests / "ltests/ltests.c", DRIVER_SHA)
            check = work / "checkheap.c"
            check.write_text("#define LUAI_ASSERT\n" + "".join(
                code[1:30] + code[31:35] + code[286:710]), encoding="ascii")
            ldo = work / "ldo.c"
            ldo.write_bytes("".join(reviewed(args.src / "ldo.c", LDO_SHA)).encode("latin1"))
            ref_probe.extend(["-DLUAI_MAXSTACK=68000", check, ldo])
            probe.append("-DWHOLE_API")
            ref_probe.append("-DWHOLE_API")
        c = build(work, "official-c", args.src, args.src / "liblua.a", *ref_probe)
        rs = build(work, "official-rs", ROOT / "src/c_api/include", library or TARGET / "release/librs_lua.a", *probe)
        for name in parts:
            file, spans, expected = cases[name]
            start, end = spans[-1]
            title = f"{file}:{start}-{end} [{name}]"
            if name in LAYOUT:
                title += f" (layout checks at {LAYOUT[name]})"
            ref, cmsg = run(c, name, expected, modules)
            actual, rmsg = run(rs, name, expected, modules)
            if ref is None or actual is None:
                print(f"{title} FAIL. C {cmsg}. Rust {rmsg}")
            elif args.memerr or name in ("insert-retry", "finalizers-under-pressure", WHOLE):
                passed += 1
                events.update(ref)
                print(f"{title} PASS. C {cmsg} ({len(ref)} events). "
                      f"Rust {rmsg} ({len(actual)} events)")
            elif ref != actual:
                print(f"{title} FAIL. Driver traces differ ({len(ref)} vs {len(actual)})")
            else:
                passed += 1
                if name == "million-stack":
                    n = int(ref[-1].split("=")[1])
                    events.update(ref[:-1])
                    events.update({"pushnil": (n + 1)//2, "checkstack": n//2})
                    print(f"{title} PASS. Identical output and {n} alternating instructions")
                    continue
                events.update(ref)
                print(f"{title} PASS. Identical output and {len(ref)} driver events")
    ops = (OPS | EXTRA_OPS | STATE_OPS | PANIC_OPS | ALLOCATOR_OPS) & events.keys()
    if args.whole_memerr or args.whole_api:
        if args.counts:
            print(" ".join(f"{k}={events[k]}" for k in sorted(events)))
        return int(passed != 1)
    variable = args.memerr or {"insert-retry", "finalizers-under-pressure"} & set(parts)
    summary = ("excerpts passed on both runtimes. Reference traces" if variable
               else "excerpts matched. Matched traces")
    print(f"{passed}/{len(parts)} {summary} cover {len(ops)} "
          f"instruction names, {sum(events[k] for k in ops)} dispatches, "
          f"{len(events) - len(ops)} helper names")
    if args.counts:
        print(" ".join(f"{k}={events[k]}" for k in sorted(events)))
    return int(passed != len(parts))


if __name__ == "__main__":
    raise SystemExit(main())

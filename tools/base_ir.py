"""Measure marginal instructions per non-tail Lua call on shared bytecode."""
import argparse
from collections import Counter
import hashlib
import re
from pathlib import Path
import subprocess
import tempfile

ROOT = Path(__file__).resolve().parents[1]


def digest(file):
    return hashlib.sha256(file.read_bytes()).hexdigest()


def measure(runner, host, chunk, count, output):
    proc = subprocess.run([*runner, host, '-E', chunk, str(count)],
                          capture_output=True, text=True, timeout=120)
    if proc.returncode:
        raise RuntimeError(proc.stderr)
    elapsed, result = proc.stdout.split()
    if int(result) != count * (count + 1) or float(elapsed) < 0:
        raise ValueError(proc.stdout)
    lines = output.read_text().splitlines()
    if 'events: Ir' not in lines:
        raise ValueError('Expected Callgrind Ir only')
    total, = [int(line.split()[1]) for line in lines if line.startswith('totals:')]
    return total


def flat_costs(path, total):
    """Exclusive instruction costs. Call records repeat the callee cost."""
    costs = Counter()
    call = False
    for line in path.read_text().splitlines():
        if line.startswith("calls="):
            call = True
        elif line.startswith("0x"):
            if not call:
                parts = line.split()
                costs[int(parts[0], 16)] += int(parts[-1])
            call = False
    if costs.total() != total:
        raise ValueError("Unrecognized Callgrind cost format")
    return costs


def disassemble(host):
    out = subprocess.check_output(
        ["objdump", "-dC", "-Mintel", "--no-show-raw-insn", host], text=True)
    result = {}
    symbol = None
    for line in out.splitlines():
        header = re.match(r"^[0-9a-f]+ <(.*)>:$", line)
        if header:
            symbol = re.sub(r"::h[0-9a-f]{16}$", "", header[1])
        row = re.match(r"^ *([0-9a-f]+):\s+(\w+)(.*)", line)
        if row:
            result[int(row[1], 16)] = (symbol, row[2], row[3].split(" #")[0])
    return result


def instruction_class(op, args):
    if op in ("cmp", "test"):
        kind = "compare"
    elif op.startswith("j") and op != "jmp":
        kind = "conditional"
    elif op in ("jmp", "call", "ret"):
        kind = "transfer"
    elif op in ("push", "pop") or ("[rsp" in args and op != "lea"):
        kind = "stack"
    elif op.startswith("mov") or op == "lea":
        kind = "move_address"
    else:
        kind = "other"
    return kind


def breakdown(costs, instructions):
    """Group recurring addresses, counting each instruction exactly once."""
    classes, functions = Counter(), Counter()
    for address, delta in costs.items():
        if abs(delta) < 10000:
            continue
        if address not in instructions:
            raise ValueError(f"Unmapped recurring address {address:#x}")
        name, op, args = instructions[address]
        kind = instruction_class(op, args)
        classes[kind] += delta
        functions[name] += delta
    for label, counter in [("class", classes), ("function", functions)]:
        print(label, {k: round(v / 40000, 4) for k, v in counter.most_common()})
    print("residual", (costs.total() - classes.total()) / 40000, flush=True)


def trace_segments(valgrind, host, chunk, instructions, load_bias, expected):
    """Trace interpreter dispatch segments, Linux x86-64 PIE, Valgrind 3.24."""
    proc = subprocess.run([valgrind, "--tool=lackey", "--vex-guest-max-insns=1",
                           "--basic-counts=no", "--trace-mem=yes", "--log-fd=2",
                           host, "-E", chunk, "24"], capture_output=True,
                          check=True, timeout=120)
    if int(proc.stdout.split()[-1]) != expected:
        raise ValueError("Unexpected trace result")
    dispatches = {addr for addr, (fn, op, args) in instructions.items()
                  if fn in ("luaV_execute", "rs_lua::core::lvm::runtime::execute::run",
                            "rs_lua::core::lvm::runtime::execute::luaV_execute")
                  and op == "jmp" and re.match(r" *(r|QWORD PTR)", args)}
    segments = Counter()
    current = []
    active = False
    for match in re.finditer(rb"^I +([0-9a-f]+),", proc.stderr, re.M):
        pc = int(match[1], 16) - load_bias
        if active:
            current.append(pc)
        if pc in dispatches:
            if current and len(current) < 2000:
                segments[tuple(current)] += 1
            current.clear()
            active = True
        elif len(current) >= 2000:
            current.clear()
            active = False
    return segments


def trace_paths(valgrind, host, chunk, instructions, load_bias):
    segments = trace_segments(valgrind, host, chunk, instructions, load_bias, 24 * 25)
    # At 24 iterations the eight wrappers execute 192 GETUPVALs,
    # nine Lua functions execute 216 RETURN1s, the caller supplies
    # extra MOVEs and some of the 216 CALLs take cold growth paths.
    paths = {}
    for path, n in segments.most_common(4):
        name = {243: "MOVE", 216: "RETURN1", 192: "GETUPVAL"}.get(n)
        if 192 < n < 216:
            name = "CALL"
        if name is None or name in paths:
            raise ValueError("Unexpected dispatch shape. Check PIE bias and trace.")
        paths[name] = path
    if len(paths) != 4:
        raise ValueError("Did not find the four expected handler paths")
    return paths


def check_paths(costs, paths):
    # Match the entire PC multiset, including common instructions and
    # helpers, not just the sum of the four lengths.
    observed = Counter(pc for path in paths.values() for pc in path)
    expected = Counter({pc: round(v / 40000) for pc, v in costs.items() if abs(v) >= 10000})
    if observed != expected:
        raise ValueError("Trace paths disagree with recurring Callgrind addresses")
    print("paths including next dispatch", {k: len(v) for k, v in paths.items()})


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('luac', type=Path)
    parser.add_argument('hosts', type=Path, nargs='+')
    parser.add_argument('--wrapper', type=Path, help='Bash wrapper taking output path then host and arguments')
    parser.add_argument("--breakdown", action="store_true",
                        help="Classify recurring x86-64 instructions using GNU objdump")
    parser.add_argument("--lackey", type=Path, help="Valgrind binary for independent path checks")
    parser.add_argument("--load-bias", type=lambda value: int(value, 0), default=0x108000,
                        help="PIE load bias for Lackey, default 0x108000")
    args = parser.parse_args()
    if args.lackey:
        args.breakdown = True
    with tempfile.TemporaryDirectory() as tmp:
        root = Path(tmp)
        out = root / 'counts'
        runner = ["bash", args.wrapper.resolve(), str(out)] if args.wrapper else [
            'valgrind', '--tool=callgrind', '--dump-instr=yes',
            '--compress-pos=no', '--compress-strings=no',
            '--callgrind-out-file=' + str(out)]
        print('luac', digest(args.luac))
        for depth in (4, 8):
            chunk = root / f'depth{depth}.lc'
            subprocess.run([args.luac.resolve(), '-o', chunk, f'depth{depth}.lua'],
                           cwd=ROOT / 'tests', check=True)
            print(chunk.name, digest(chunk))
        for host in args.hosts:
            print('host', host.name, digest(host), flush=True)
            if args.breakdown:
                instructions = disassemble(host.resolve())
            if args.lackey:
                paths = trace_paths(args.lackey, host.resolve(), root / "depth8.lc",
                                    instructions, args.load_bias)
            for batch in (1, 2):
                costs = Counter()
                counts = {}
                for depth in (4, 8):
                    for n in (1000, 11000):
                        chunk = root / f'depth{depth}.lc'
                        counts[depth, n] = measure(runner, host.resolve(), chunk, n, out)
                        if args.breakdown:
                            flat = flat_costs(out, counts[depth, n])
                            if (depth == 8) == (n == 11000):
                                costs.update(flat)
                            else:
                                costs.subtract(flat)
                marginal = ((counts[8, 11000] - counts[8, 1000])
                            - (counts[4, 11000] - counts[4, 1000])) / 40000
                print('batch', batch, counts, 'Ir/layer', marginal, flush=True)
                if args.breakdown:
                    if costs.total() / 40000 != marginal:
                        raise ValueError("Instruction attribution does not reconcile")
                    breakdown(costs, instructions)
                    if args.lackey:
                        check_paths(costs, paths)


if __name__ == '__main__':
    main()

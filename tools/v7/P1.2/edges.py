"""Count named Callgrind call edges. Includes nested allocator calls, not byte totals."""
from collections import Counter
from pathlib import Path
import re
from layers import cases


def edges(file):
    lines = Path(file).read_text().splitlines()
    names = {}
    calls = Counter()
    for line in lines:
        m = re.match(r'c?fn=\((\d+)\) (.+)', line)
        if m:
            names[m[1]] = m[2]
        if line.startswith('cfn='):
            target = line.split('(')[1].split(')')[0]
        if line.startswith('calls='):
            calls[target] += int(line.split()[0][6:])
    result = Counter()
    for key, value in calls.items():
        result[names.get(key, '?')] += value
    return result


if __name__ == '__main__':
    for case in cases:
        for host in ['C','V6','R']:
            a, b = [edges(f'{case}-{host}-{n}.cg') for n in (10000,20000)]
            print(case, host, *(b[k]-a[k] for k in ('malloc','calloc','realloc','free')))


def guard(path):
    """Partition incoming rs_invoke_c and outgoing wrapper edges on line-only traces."""
    lines = Path(path).read_text().splitlines()
    names = {}
    for line in lines:
        m = re.match(r'c?fn=(\(\d+\)) (.+)', line)
        if m:
            names[m[1]] = m[2]
    incoming = bodies = calls = 0
    current = ''
    for i, line in enumerate(lines):
        if line.startswith('fn='):
            current = names.get(line.split()[0][3:], '')
        if line.startswith('cfn='):
            target = names.get(line.split()[0][4:], '')
            if not lines[i+1].startswith('calls='):
                raise ValueError(line)
            cost = int(lines[i+2].split()[1])
            if target == "rs_invoke_c'2":
                incoming += cost
                calls += int(lines[i+1].split()[0][6:])
            if current == "rs_invoke_c'2" and target.startswith('rs_wrap_'):
                bodies += cost
    return calls, incoming-bodies, bodies


if __name__ == '__main__':
    # The outer CLI guard encloses the whole script. Only the nested '2
    # context is relevant for these two synchronous, non-reentrant cases.
    for name in ('ast', 'combat', 'motion'):
        traces = [guard(f'{name}-V6-{n}.cg') for n in (7,14)]
        print(name, 'guard', *[b-a for a,b in zip(*traces)])

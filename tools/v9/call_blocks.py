"""Print steady hot addresses from uncompressed Callgrind for a 10000-iteration loop."""
import collections
import subprocess
import sys

symbols=collections.Counter()
hits=collections.Counter()
skip=False
for line in open(sys.argv[1]):
    if line.startswith('fn='):
        fn=line.rstrip()[3:]
    if line.startswith('calls='):
        skip=True
    if line.startswith('0x'):
        if not skip:
            pc,_,cost=line.split()
            if int(cost)>=9900:
                symbols[fn]+=int(cost)
                hits[int(pc,16)]+=int(cost)
        skip=False
print(symbols.most_common(15),file=sys.stderr)
asm=subprocess.check_output(['objdump','-d','--no-show-raw-insn',sys.argv[2]],text=True)
for line in asm.splitlines():
    pc,_,_=line.strip().partition(':')
    if pc and all(c in '0123456789abcdef' for c in pc) and int(pc,16) in hits:
        print(round(hits[int(pc,16)]/10000),line.split('<')[0])

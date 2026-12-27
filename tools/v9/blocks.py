"""V9.3 fixed block slots for the pinned 1.100.1 full ThinLTO assembly."""
from pathlib import Path
import sys,re,subprocess
# Boundaries follow unconditional transfers, never executed as padding.
groups={"poll":[10],"dispatch":[26],"key":[29,84],"read":[395,396],
        "write":[1171],"math":[204,342,879,1157],"loop":[372,482,810]}
ends=[42,33,208,346,378,403,489,813,882,919,1185]
src=Path("orig.s").read_text()
if ".Lfunc_begin537:" not in src or "12luaV_execute:\n.Lfunc_begin537:" not in src:
    raise SystemExit("unexpected ThinLTO assembly")
pos={int(n):int(a,16) for a,n in re.findall(r'(\w+) t spot(\d+)',Path("spots").read_text())}
selected=set(sys.argv[1].split(','))
assert selected <= set(groups)|{'none','all'}
slots={n:k for k,g in groups.items() for n in g}
for j,n in enumerate(sorted([*slots,*ends],key=pos.get),1):
    label=f".LBB537_{n}:"
    left,right=src.split(label)
    assert left.rstrip().splitlines()[-1].strip().startswith(('jmp','.p2align'))
    shift=(int(sys.argv[2]) if len(sys.argv)>2 else 16) if n in slots and ('all' in selected or slots[n] in selected) else 0
    src=left+f"\t.org {pos[n]+64*j+shift}, 0x90\n"+label+right
if len(sys.argv)>3:
    # Entry-only padding. All hot backedges land after the fill.
    phase=int(sys.argv[3])
    assert 0 <= phase < 64 and sys.argv[1:3]==["poll","-48"]
    key="\t.p2align\t4\n.LBB537_18:"
    assert src.count(key)==1
    src=src.replace(key,f"\t.org {0x160+phase}, 0x90\n.LBB537_18:")
Path("vm.s").write_text(src)
subprocess.run(['rustc','-Awarnings','--crate-type','lib','--emit=obj','-o','test.o','asm.rs'],check=True)

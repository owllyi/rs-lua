from collections import Counter
from pathlib import Path
import csv

with open('ledger.csv','w') as out:
    w=csv.writer(out,lineterminator='\n')
    w.writerow(['host','dispatch','before_through_call','return_branch','restore','trap_and_jump','total'])
    for h in ['C','V6']:
        d=Counter()
        for line in Path('../v634/vm.txt').read_text().splitlines():
            a,b,k,x,s=line.split(maxsplit=4)
            if a==h and b=='luaV_execute':
                d[int(x,16)]+=int(k)
        for line in Path(f'../v632/v632-{h}-MOVE.txt').read_text().splitlines():
            k,x,s=line.split(maxsplit=2)
            d[int(x,16)]-=3*int(k)
        assert all(k in (0,1) for k in d.values())
        ranges=[(0x1edc0,0x1edd5),(0x1f2a0,0x1f2db),(0x1f2e0,0x1f2e3),
                (0,0),(0x1f2e9,0x1f2ed)] if h=='C' else [
                (0xb8d40,0xb8e35),(0xb9e44,0xba004),(0xba009,0xba01a),
                (0xbde00,0xbde5f),(0xbcfeb,0xbcff3)]
        totals=[sum(k for addr,k in d.items() if lo<=addr<=hi) for lo,hi in ranges]
        assert sum(totals)==sum(d.values())==dict(C=30,V6=87)[h]
        w.writerow([h,*totals,sum(totals)])

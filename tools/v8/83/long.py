import csv,sys,statistics
from collections import defaultdict
from pathlib import Path

root=Path(sys.argv[1])
data={}
groups=defaultdict(set)
with (root/('confirm.csv' if len(sys.argv)>2 else 'long.csv')).open() as f:
    for b,i,l,k,h,n,w,x,ms in list(csv.reader(f))[1:]:
        key=(l,k,h,int(b),int(i))
        if key in data:raise ValueError(key)
        data[key]=float(ms)
        groups[l,k].add(h)
for (l,k),hosts in sorted(groups.items()):
    for h in sorted(hosts-{'base','C'}):
        ratios=[statistics.median(data[l,k,h,b,i]/data[l,k,'base',b,i] for i in range(20))
                for b in (0,1)]
        print(l,k,h,*[round(x,5) for x in ratios])

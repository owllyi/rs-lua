from statistics import median
import csv
rows=list(csv.DictReader(open('sweep.csv')))
for op in ('read','write'):
    for n in ('16','1024','65536'):
        c,v,r=[[float(x['ns']) for x in rows if (x['size'],x['op'],x['host'])==(n,op,h)] for h in ('C','V6','reverse')]
        ratios=[a/b for a,b in zip(r,v,strict=True)]
        print(op,n,*[round(median(z),3) for z in (c,v,r,ratios)],sum(x<1 for x in ratios))

import csv
from statistics import median
import sys
rows=list(csv.reader(open(sys.argv[1])))[1:]
for k in dict.fromkeys(x[1] for x in rows):
    a,b,c,d=[[float(x[3]) for x in rows if x[1:3]==[k,h]] for h in ('C','old','inline','full')]
    print(k,*[round(median(v),2) for v in (a,b,c,d)],*[round(median(i/j for i,j in zip(d,v)),3) for v in (a,b)])

import sys
import csv,random,statistics
m=statistics.median
rng=random.Random(69)
rows=list(csv.reader(open(sys.argv[1])))[1:]
for k in sorted(set(r[1] for r in rows)):
    c,g,r,d=[[float(x[3]) for x in rows if x[1:3]==[k,h]] for h in ("C","guard","repeat","direct")]
    def ratio(x,y):
        return m(i/j for i,j in zip(x,y))
    pairs=[i/j for i,j in zip(d,g)]
    b=sorted(m(rng.choices(pairs,k=len(pairs))) for _ in range(5000))
    print(k,*[round(x,4) for x in (ratio(g,c),ratio(d,c),ratio(d,g),b[125],b[4874],ratio(r,g),ratio(d,r))])

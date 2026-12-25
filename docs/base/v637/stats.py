from statistics import median as med
import csv
def rows(file):
    with open(file) as f:return list(csv.DictReader(f))
d={(t['case'],t['host'],int(t['cpu']),int(t['round'])):float(t['seconds']) for t in rows('time.csv')}
assert len(d)==720
for k in sorted({key[0] for key in d}):
    def ratio(a,b):
        return [d[k,a,c,r]/d[k,b,c,r] for c in (2,3) for r in range(10)]
    x=ratio('trial','V6')
    print(k,*[round(med(t),4) for t in (ratio('V6','C'),ratio('trial','C'),x,x[:10],x[10:],[abs(1-y) for y in ratio('repeat','V6')])],sum(y<1 for y in x))
a=rows('ir.csv')
assert len(a)==27
for k in sorted({t['case'] for t in a}):
    b={t['host']:[float(y) for y in list(t.values())[2:]] for t in a if t['case']==k}
    print(k,*[b[h][0] for h in ['C','V6','trial']],*[round(x-y,2) for x,y in zip(b['trial'],b['V6'])])

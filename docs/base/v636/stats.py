from statistics import median
import csv
def data(p):
    with open(p) as f:return list(csv.DictReader(f))
rows=data('time.csv')
d={(r['case'],r['host'],int(r['cpu']),int(r['round'])):float(r['seconds'])*1e9/int(r['n'])/(256 if int(r['n'])==1200 else 1) for r in rows}
assert len(d)==720
pairs=[('echo','numeric'),('synthetic','echo'),('indexed','synthetic'),('builtin','numeric'),('builtin','echo'),('combat','combat_num'),('path','path_num')]
for k,b in pairs:
    def get(name,h):
        return [d[name,h,c,i] for c in (2,3) for i in range(10)]
    def diff(x,y):
        return [a-b for a,b in zip(x,y)]
    def change(h):
        return diff(get(k,h),get(b,h))
    for h in ['V6','B']:
        extra=diff(change(h),change('C'))
        noise=list(map(abs,diff(change('V6'),change('repeat'))))
        print(k,b,h,*[round(median(x),2) for x in (get(k,'C'),get(k,h),change('C'),change(h),extra,extra[:10],extra[10:],noise)],sum(x>0 for x in extra))
ir=data('ir.csv')
if len(ir)==18:
    costs={(r['case'],r['host']):[float(x) for x in list(r.values())[2:]] for r in ir}
    for k,b in pairs:
        gaps=lambda n:diff(costs[n,'V6'],costs[n,'C'])
        print(k,b,*[round(x,2) for x in diff(gaps(k),gaps(b))])

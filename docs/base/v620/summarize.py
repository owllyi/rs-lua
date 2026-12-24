import statistics,csv,collections
for path,keys in [('business.csv',['case']),('shift.csv',['metric','shift'])]:
    g=collections.defaultdict(lambda:collections.defaultdict(list))
    for r in csv.DictReader(open(path)):
        g[tuple(r[k] for k in keys)][r['host']].append(float(r['per_rep']))
    for k,rows in g.items():
        c,v,t=[statistics.median(rows[h]) for h in ('C','V6','typed')]
        print(*k,*[round(x,2) for x in (c,v,t,100*(t/v-1))])

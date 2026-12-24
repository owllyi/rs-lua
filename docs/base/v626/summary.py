import csv,statistics
rows=list(csv.DictReader(open('time.csv')))
for k in ['insert','grow','restore','hit']:
    c,v,o,t=[[float(x['ns']) for x in rows if x['case']==k and x['host']==h] for h in ['C','V6','one','split']]
    assert len(c)==len(v)==len(o)==21
    ratios=[a/b for a,b in zip(t,v)]
    print(k,*[round(statistics.median(a),3) for a in [c,v,o,t,ratios]],sum(x<1 for x in ratios))

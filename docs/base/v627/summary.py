import csv,statistics
rows=list(csv.DictReader(open('time.csv')))
for k in ['insert','grow','restore','hit']:
    g=[[float(x['ns']) for x in rows if x['case']==k and x['host']==h] for h in ('C','V6','one','boundary','both')]
    assert all(len(a)==21 for a in g)
    print(k,*[round(statistics.median(a),3) for a in g],*[round(statistics.median(x/y for x,y in zip(g[a],g[b])),3) for a,b in [(3,1),(4,3),(4,1)]])

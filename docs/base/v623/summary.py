import csv,statistics
rows=list(csv.DictReader(open('samples.csv')))
for m in ['ns','Ir']:
    for k in ['0','1','-1','hot0','hot1','miss']:
        g=[[float(x['value']) for x in rows if x['case']==k and x['metric']==m and x['host']==h] for h in ['C','V6','typed','int']]
        if all(g):
            print(m,k,*[round(statistics.median(v),2) for v in g],round(statistics.median(a/b for a,b in zip(g[3],g[2])),3))

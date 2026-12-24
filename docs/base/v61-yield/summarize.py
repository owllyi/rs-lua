from statistics import median as M
import csv
for s in [4201,4202]:
 d={(r['case'],r['round'],r['host']):float(r['cpu_ms']) for r in csv.DictReader(open(f'matrix/{s}.csv'))}
 for k in sorted(set(k for k,i,h in d)):
  print(s,k,*[round(M(d[k,str(i),'main']/d[k,str(i),h] for i in range(12)),3) for h in ['c','v5','old']])

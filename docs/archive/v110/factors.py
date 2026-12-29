from pathlib import Path
from statistics import median
import csv
for directory in sorted(Path('data').glob('factors*')):
 data={}
 for row in csv.DictReader(open(directory/'time.csv')):
  data.setdefault(row['case'],{}).setdefault(row['host'],[]).append(float(row['ms'])*1e6/int(row['reps'])/4096)
 print(directory)
 for case in 'objects method direct cached fields scalar'.split():
  d=data[case]
  print(case,*[round(median(d[h]),2) for h in ['C','base','repeat']],*[round(median(x-y for x,y in zip(d[h],d['C'])),2) for h in ('base','repeat')])

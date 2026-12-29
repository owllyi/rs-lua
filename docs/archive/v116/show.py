import csv
for job in ['suite','steps']:
 rows=list(csv.DictReader(open('data/'+job+'-paired.csv')))
 names='core libraries stress short calls combat orders template middleclass'.split() if job=='suite' else list(dict.fromkeys(r['case'] for r in rows))
 print(*names)
 for h in dict.fromkeys(r['role'] for r in rows):
  a={r['case']:r for r in rows if r['role']==h}
  print(h,*[a[k]['pct'] for k in names],a[names[0]]['first'],a[names[0]]['second'])

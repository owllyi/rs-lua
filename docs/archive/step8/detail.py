import csv
rows=list(csv.DictReader(open('counts.csv')))
assert len(rows)==144
with open('hits.csv','w') as f:
 w=csv.writer(f);w.writerow(['case','on_dispatch','noQ_dispatch','noI_dispatch','both_dispatch','ip_hits','field_hits','Q','Q_heads'])
 for x in rows:
  if x['mode']!='on':continue
  c=x['case']
  w.writerow([c,*[z['dispatch'] for z in rows if z['case']==c],x['ip_hits'],x['field_hits'],x['Q'],' '.join(str(i)+'='+x[str(i)] for i in range(86,111) if int(x[str(i)]))])

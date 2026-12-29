import csv,statistics as st,math
for path,col in [('four','omni'),('step8','omni/C')]:
 rows=list(csv.DictReader(open('previous-four.csv' if path=='four' else 'previous-step8.csv')))
 r={x['case']:float(x[col]) for x in rows if not x['case'].startswith('group_') and x.get('batch','all')=='all'}
 r=dict(list(r.items())[:24])
 print(path,len(r),sum(x<1 for x in r.values()),st.geometric_mean(r.values()))
 high=['scheduler','records','packet','routing']
 print({k:r[k] for k in high},st.geometric_mean(v for k,v in r.items() if k not in high),sum(math.log(r[k]) for k in high)/sum(map(math.log,r.values())))

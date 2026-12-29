from pathlib import Path
import csv,math,statistics as st,json
root=Path(__file__).resolve().parent/'inputs'
cases=[c for c,g in json.load(open(root/'one/meta.json'))['cases'].items() if g not in ['stress','libraries']]
assert len(cases)==24
rows=list(csv.DictReader(open(root/'counters.csv')))
with open('coverage.csv','w') as f:
 w=csv.writer(f)
 w.writerow('case C_ratio primary field_pct call_pct move_pct dynamic_index_pct'.split())
 for c in cases:
  def n(keys):return st.median(sum(int(r[k]) for k in keys) for r in rows if r['case']==c)
  total=n([k for k in rows[0] if k.isupper()])
  ratio=st.geometric_mean(float(r['ratio']) for b in ['one','two'] for r in csv.DictReader(open(root/(b+'.csv'))) if r['batch']=='all' and r['host']=='base' and r['name']==c and r['level']=='case')
  w.writerow([c,round(ratio,3),total,*[round(100*n(t.split())/total,1) for t in ['GETFIELD SETFIELD SELF GETTABUP','CALL RETURN RETURN0 RETURN1 TAILCALL','MOVE','GETTABLE SETTABLE GETI SETI']]])

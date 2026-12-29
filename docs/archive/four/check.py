import csv
d=list(csv.DictReader(open('data/cpu_ms.csv')))
for r in d:
 if r['case'] in ['combat','pool','motion','objects','orders','matrix','closure','template','middleclass','ast','path','behavior','join','spatial']:
  print(r['case'],*[round(float(r[x]),3) for x in ['rs','rust','omni','rs_omni']])
for h in ['rs_rust','rs_omni']:
 a=[r for r in d if not r['case'].startswith('group_') and r['category'] not in ['libraries','stress']]
 print(h,'rs faster',sum(float(r[h])<1 for r in a),'vs',len(a))

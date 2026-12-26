import csv,sys
from pathlib import Path
root=Path(sys.argv[1])
def read(name):
    with (root/(name+'.csv')).open() as f:
        return {x['case']:{k:int(v) for k,v in x.items() if k not in ('case','top_edges')} for x in csv.DictReader(f)}
a,b,u,v=map(read,['o2','o4','f2','f4'])
assert len(a)==32 and a.keys()==b.keys()==u.keys()==v.keys()
rows=[]
for k in a:
    for x,y in [(a[k],u[k]),(b[k],v[k])]:
        assert not x['outside'] and x['O']==y['dispatch'], (k,x['O'],y['dispatch'])
    diff=lambda j: b[k][j]-a[k][j]
    ir=v[k]['Ir']-u[k]['Ir']
    n=sum(v[k][j]-u[k][j] for j in ['bfd48','c0e73','c225f','c3790'])
    assert 0<=n<=diff('B') and ir>0
    rows.append([k,ir,diff('O'),n,diff('B'),diff('N'),round(200*n/ir,3),round(200*diff('B')/ir,3),round(1000*diff('W')/diff('O'),2)])
w=csv.writer(sys.stdout,lineterminator='\n')
w.writerow('case delta_Ir delta_dispatch selected_tests jump_sites numeric_order selected_pct all_jump_model_pct restores_per_1k'.split())
w.writerows(rows)

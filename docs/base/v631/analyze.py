import csv,statistics as st,math
def rows(p):
    return list(csv.DictReader(open(p)))
def ratios(p,h,b):
    data={(r['case'],r.get('cpu',r.get('batch')),r['round'],r['host']):float(r.get('ms',r.get('seconds'))) for r in rows(p)}
    return {k:st.median(v/data[n,i,j,b] for (n,i,j,x),v in data.items() if n==k and x==h) for k in sorted(set(t[0] for t in data))}
for h in ['V6','typed','reuse','repeat']:
    for b in ['C','V6']:
        print(h,b,*[round(x,4) for x in ratios('times.csv',h,b).values()])
cases=rows('coverage.csv')
for v,h in [(620,'typed'),(628,'select'),(628,'reuse')]:
    p=f'../v{v}/full/time.csv'
    r=ratios(p,h,'V6')
    c=ratios(p,h,'C')
    for group in ['heavy','light','zero','no_write']:
        keys=[t['case'] for t in cases if dict(heavy=float(t['SETFIELD'])>=100,light=0<float(t['SETFIELD'])<100,zero=float(t['SETFIELD'])==0,no_write=all(float(t[x])==0 for x in ('SETFIELD','SETTABLE','SETI')))[group]]
        if keys:print(h,group,len(keys),round(st.geometric_mean(r[k] for k in keys),4),*(f'{k}={r[k]:.3f}/{c[k]:.3f}' for k in keys if group=='heavy'))
assert len(rows('matched.csv'))==512
for pad,shift in [(1376,0),(1440,16),(1456,32),(1472,48)]:
    print(pad,shift,*[round(x,4) for x in ratios('matched.csv',f'reuse-{shift}',f'V6-{pad}').values()])
for v,h in [(620,'typed'),(628,'reuse')]:
    p=f'../v{v}/full/time.csv'
    a=ratios(p,h,'V6')
    b=ratios(p,'V6','C')
    keys=[t['case'] for t in cases if float(t['SETFIELD'])>=100]
    print(h,'heavy-only multiplier',round(math.prod(a[k] for k in keys)**(1/26),5),
          'zero-only multiplier',round(math.prod(a[t['case']] for t in cases if float(t['SETFIELD'])==0)**(1/26),5))
    print('five at C',round(math.prod(b[k] for k in keys)**(-1/26),5))

import csv,statistics as st,random
r=list(csv.DictReader(open('long.csv')))
a=list(csv.DictReader(open('hot.csv')))
rng=random.Random(613)
for k in ('add4','matrix'):
    def times(h):
        return [float(x['seconds']) for x in r if x['host']==h and x['case']==k]
    print(k)
    for h in ('C','before','repeat','common','combined'):
        v=times(h)
        assert len(v)==32
        b=[i/j for i,j in zip(v,times('common'))]
        c=[i/j for i,j in zip(v,times('C'))]
        z=sorted(st.median(rng.choices(b[:16],k=16)+rng.choices(b[16:],k=16)) for _ in range(2000))
        op=[x for x in a if x['loop']==k and x['host']==h]
        ir=sum(int(x['weight']) for x in op)
        stack=sum(int(x['weight']) for x in op if '(%rsp)' in x['asm'] and not x['asm'].startswith('lea'))
        print(h,ir,stack,*[round(i,4) for i in (st.median(c),st.median(b),z[50],z[1949])])

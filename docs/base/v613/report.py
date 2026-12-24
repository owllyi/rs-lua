import csv,statistics as st,random
r=list(csv.DictReader(open('time.csv')))
a=list(csv.DictReader(open('hot.csv')))
rng=random.Random(613)
for k in ('empty','add','add4','read','matrix','update'):
    def times(h):
        return [float(x['seconds']) for x in r if x['host']==h and x['case']==k]
    print(k)
    for h in ('C','before','repeat','write','jump','both','split'):
        v=times(h)
        assert len(v)==24
        b=[i/j for i,j in zip(v,times('before'))]
        c=[i/j for i,j in zip(v,times('C'))]
        z=sorted(st.median(rng.choices(b[:12],k=12)+rng.choices(b[12:],k=12)) for _ in range(2000))
        op=[x for x in a if x['loop']==k and x['host']==h]
        ir=sum(int(x['weight']) for x in op)
        stack=sum(int(x['weight']) for x in op if '(%rsp)' in x['asm'] and not x['asm'].startswith('lea'))
        print(h,ir,stack,*[round(i,4) for i in (st.median(c),st.median(b),z[50],z[1949])])

import csv,random,statistics as st
def read(name):
    d={}
    for r in csv.DictReader(open(name+'.csv')):
        d.setdefault((r['case'],r['host']),{})[r['cpu'],r['round']]=float(r['seconds'])
    return d
rng=random.Random(615)
addresses={r['name']:int(r['address'],16) for r in csv.DictReader(open('verify.csv'))}
s=read('screen')
d=read('confirm')
def ratios(data,k,a,b,n):
    return [[data[k,a][cpu,str(i)]/data[k,b][cpu,str(i)] for i in range(n)] for cpu in ('2','3')]
with open('layout.csv','w') as f:
    w=csv.writer(f,lineterminator='\n')
    w.writerow(['host','address','mod4096','mod64','add4_over_C','matrix_over_C'])
    for a,x in addresses.items():
        w.writerow([a,hex(x),x%4096,x%64,*[round(st.median(sum(ratios(s,k,a,'C',5),[])),4) for k in ('add4','matrix')]])
pairs=[('combined-0','common-0'),('repeat','common-0'),('common-720','common-0'),
       ('common-4048','common-0'),('common-4816','common-4048'),
       ('combined-0','combined-3280'),('combined-4048','combined-3280'),
       ('combined-0','common-720'),('combined-3280','common-4048'),
       ('combined-4048','common-4816')]
for k in ('add4','matrix'):
    for a,b in pairs:
        x,y=ratios(d,k,a,b,12)
        ci=sorted(st.median(rng.choices(x,k=12)+rng.choices(y,k=12)) for _ in range(4000))
        print(k,a,b,*[round(t,4) for t in [st.median(x+y),ci[100],ci[3899],st.median(x),st.median(y)]])
d=read('phase')
print('phase')
pairs=[(f'combined-{16+i}',f'common-{784+i}') for i in (0,16,32,48)]
pairs += [(f'{h}-{n+i}',f'{h}-{n}') for h,n in [('common',784),('combined',16)] for i in (16,32,48)]
for k in ('add4','matrix'):
    for a,b in pairs:
        x,y=ratios(d,k,a,b,12)
        ci=sorted(st.median(rng.choices(x,k=12)+rng.choices(y,k=12)) for _ in range(4000))
        print(k,a,b,*[round(t,4) for t in [st.median(x+y),ci[100],ci[3899],st.median(x),st.median(y)]])
with open('relative.csv','w') as f:
    w=csv.writer(f,lineterminator='\n')
    w.writerow(['mode','case','host','ratio_to_C'])
    for mode in ('confirm','phase'):
        data=read(mode)
        for k,a in sorted(data):
            w.writerow([mode,k,a,round(st.median(sum(ratios(data,k,a,'C',12),[])),4)])

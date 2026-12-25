import csv
from statistics import median as med

def load(file,n):
    data={(int(x['cpu']),int(x['round']),x['host'],x['case']):float(x['seconds'])*1e9
          for x in csv.DictReader(open(file))}
    assert len(data)==n
    return data

d=load('times.csv',864)
for cpu in (2,3):
    for h in ('A','B','repeat'):
        def slope(a,b,x,r):
            return (d[cpu,r,x,str(b)]-d[cpu,r,x,str(a)])/((b-a)*500000)
        for a,b in [(0,1),(1,4),(0,4)]:
            def s(x):
                return [slope(a,b,x,r) for r in range(12)]
            delta=[x-y for x,y in zip(s(h),s('C'))]
            noise=[abs(x-y) for x,y in zip(s('repeat'),s('A'))]
            print(cpu,h,a,b,*[round(med(t),2) for t in (s('C'),s(h),delta,noise)],sum(x>0 for x in delta))
for k,n in dict(ast=140,combat=50,pool=160,path=70,behavior=60,events=75).items():
    print(k,*[round(med(v/n for (_,_,x,y),v in d.items() if x==h and y==k)) for h in ('C','A','B')])
d=load('pool.csv',400)
for cpu in (2,3):
    for h in ('A','B','repeat'):
        def gap(k,r):
            return (d[cpu,r,h,k]-d[cpu,r,'C',k])/409600
        ks=['base','read','both','outer','scalar']
        print(cpu,h,*[round(med(gap(k,r) for r in range(10)),2) for k in ks],
              *[round(med(gap(k,r)-gap(j,r) for r in range(10)),2)
                for k,j in [('base','read'),('read','both'),('base','both'),('outer','scalar')]])
d=load('fixed.csv',240)
for cpu in (2,3):
    for h in ('A','B','repeat'):
        for k in ('field','array'):
            def effect(x,r):
                return (d[cpu,r,x,k]-d[cpu,r,x,'local'])/1600000
            def group(x):
                return [effect(x,r) for r in range(10)]
            delta=[x-y for x,y in zip(group(h),group('C'))]
            noise=[abs(x-y) for x,y in zip(group('repeat'),group('A'))]
            print(cpu,h,k,*[round(med(t),2) for t in (group('C'),group(h),delta,noise)],sum(x>0 for x in delta))

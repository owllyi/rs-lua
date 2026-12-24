import csv,statistics,itertools
r=list(csv.reader(open('times.csv')))[1:]
ir={(k,h):int(n) for k,h,n in list(csv.reader(open('instructions.csv')))[1:]}
gap={}
for k in sorted(set(x[1] for x in r)):
    a,b=[[float(x[3]) for x in r if x[1:3]==[k,h]] for h in ('C','direct')]
    gap[k]=ir[k,'direct']-ir[k,'C']
    print(k,gap[k],round(statistics.median(y/x for x,y in zip(a,b)),3))
for i in range(3):
    changes=[]
    for perm in itertools.permutations(range(3)):
        s=list('NAB')
        for j in perm:
            old=gap[''.join(s)]
            s[j]='IKM'[j]
            if j==i:
                changes.append(gap[''.join(s)]-old)
    print(i,round(statistics.mean(changes)),min(changes),max(changes))

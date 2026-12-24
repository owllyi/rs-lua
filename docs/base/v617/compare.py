import csv, statistics
def load(path):
    data={}
    for r in list(csv.reader(open(path)))[1:]:
        data.setdefault(tuple(r[-3:-1] if 'time' in path else r[:2]),[]).append(float(r[-1]))
    return {k:statistics.median(v) for k,v in data.items()}
for metric in ['ir','time']:
    a,b=[load(d+metric+'.csv') for d in ('','unroll/')]
    print(metric,'C V6 delta ratio')
    for k,h in a:
        if h=='C':
            c,v=[(b[k,i]-a[k,i])/7 if k!='empty' else a[k,i] for i in ('C','V6')]
            print(k,*(round(x,2) for x in (c,v,v-c,v/c)))

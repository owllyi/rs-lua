import math,csv,statistics as st,random,collections
d=collections.defaultdict(dict)
for x in csv.DictReader(open('confirm.csv')):d[x['batch'],x['round']][x['host']]=math.log(float(x['cpu_ms']))
assert len(d)==48
rng=random.Random(415)
for metric in [lambda v:(v['field']+v['field2']-v['on']-v['repeat'])/2,lambda v:v['field2']-v['field'],lambda v:v['repeat']-v['on']]:
 blocks=[[metric(d[str(j),str(r)]) for r in range(4)] for j in range(12)]
 def ratio(b):return round(math.exp(st.median(x for z in b for x in z)),4)
 z=sorted(ratio([rng.choices(b,k=4) for b in blocks]) for i in range(3000))
 print(ratio(blocks),z[75],z[2924],ratio(blocks[:6]),ratio(blocks[6:]))

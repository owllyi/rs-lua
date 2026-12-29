from collections import defaultdict
import csv,statistics as st,math,json,random
rng=random.Random(951)
core=list(json.load(open('meta.json'))['cases'])[:24]
f=open('intervals.csv','w')
w=csv.writer(f);w.writerow('test case pair ratio low high'.split())
def calc(name,items,labels):
 d=defaultdict(dict)
 for x in csv.DictReader(open(name+'.csv')):
  k=x.get('case','combat'),int(x['batch']),int(x['round'])
  h=x['host']+('_'+x['variant'] if 'variant' in x else '')
  assert h not in d[k]
  d[k][h]=float(x['cpu_ms'])
 nb,nr,nh={'main':(2,8,8),'focus':(4,8,8),'cross':(2,12,12)}[name]
 assert len(d)==nb*nr*{'main':36,'focus':4,'cross':1}[name] and all(len(v)==nh for v in d.values())
 for item in items:
  for a,b in labels:
   rows=[[[math.log(d[c,j,r][a]/d[c,j,r][b]) for r in range(nr)] for j in range(nb)] for c in (core if item=='core' else [item])]
   def val(rand):
    return math.exp(sum(st.median(t for block in row for t in (rng.choices(block,k=nr) if rand else block)) for row in rows)/len(rows))
   z=sorted(val(1) for i in range(3000))
   w.writerow([name,item,a+'/'+b,*[round(t,4) for t in (val(0),z[75],z[2924])]])
calc('main',['core','combat','motion','events','objects','pool','ast','spatial','path'],[(a,'on') for a in 'repeat omni noI noQ both'.split()]+[('rs','omni'),('rs','both')])
calc('focus',['combat','motion','events','spatial'],[(a,'on') for a in 'repeat noI field pair other loop table'.split()])
calc('cross',['combat'],[(a+'_'+b,a+'_orig') for a in ['C','rs','omni'] for b in ['num','reg','both']]+[('rs_'+b,'omni_'+b) for b in ['orig','num','reg','both']])

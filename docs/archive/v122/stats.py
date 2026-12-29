import csv,math,statistics as st,collections,sys,json
cs=list(json.load(open('meta.json'))['cases'])
groups={'core':cs[:24],'library':cs[24:32],'stress':cs[32:],'type':['ast','middleclass'],'float':['motion','fp'],'negative':['motion','closure','orders','matrix']}
groups['other22']=[c for c in cs[:24] if c not in ('motion','ast')]
def read(test):
 data=collections.defaultdict(dict);checks={};order=collections.defaultdict(list)
 for x in csv.DictReader(open(test+'.csv')):
  c=x['case'];h=x['host'];key=(c,int(x['batch']),int(x['round']))
  assert h not in data[key]
  data[key][h]=math.log(float(x['ms']))
  v=(x['reps'],x['warm'],x['checksum']);assert checks.setdefault(c,v)==v
  order[key].append(h)
 for c,b in {(k[0],k[1]) for k in order}:
  rows=[v for (cc,j,r),v in order.items() if c==cc and j==b];n=len(rows)
  assert all(len(r)==n for r in rows)
  assert all(len(set(col))==n for col in zip(*rows))
  assert len({p for r in rows for p in zip(r,r[1:])})==n*(n-1)
 print(test,sum(map(len,data.values())))
 return data
def calc(test):
 d=read(test)
 def val(x,h):return x[h] if h in x else (x['base']+x['repeat'])/2 if h=='B' else (x[h+'a']+x[h+'b'])/2
 sw=test=='switch'
 pairs=[(x,'B') for x in ('t','ta','tm','tam')]+[(x,'t') for x in ('ta','tm','tam')]+[('repeat','base')]
 if test=='focus': pairs=[(h,'base') for h in ['a','m','am','t','ta','tm','tam']]+[('ta','a'),('tm','m'),('tam','am'),('tam','t'),('tm','t')]
 if test=='confirm': pairs=[('tm','base'),('baseb','basea'),('tmb','tma')]
 subjects=set(k[0] for k in d)
 with open(test+'-summary.csv','w') as f:
  w=csv.writer(f);w.writerow('case ratio median mean batch1 batch2 batch3 batch4'.split())
  for h,k in pairs:
   out={}
   for c in sorted(subjects):
    by=collections.defaultdict(list)
    for (cc,j,r),x in d.items():
     if c==cc:by[j].append(val(x,h)-val(x,k))
    z=sum(by.values(),[])
    out[c]=[st.median(z),st.mean(z)]+[st.median(v) for v in by.values()]
   for label,items in groups.items():
    if subjects.issuperset(items):out[label]=[st.mean(v) for v in zip(*(out[c] for c in items))]
   for c,row in out.items():w.writerow([c,h+'/'+k,*[round(100*math.expm1(z),2) for z in row]])
for t in sys.argv[1:]:calc(t)

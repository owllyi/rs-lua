import csv,collections,statistics as st,math,sys
core=list(__import__('json').load(open('meta.json'))['cases'])
for test in sys.argv[1:]:
 rows=collections.defaultdict(dict)
 for x in csv.DictReader(open(test+'.csv')):
  k=(x['case'],x['batch'],x['round']);h=x['host'];assert h not in rows[k]
  rows[k][h]=math.log(float(x['ms']))
 names=list(next(iter(rows.values())))
 cs=[c for c in core+['extra'] if any(k[0]==c for k in rows)]
 groups={'core':cs[:24],'lib':cs[24:32],'stress':cs[32:],'ip5':[c for c in cs if c in ['combat','events','path','spatial','scheduler']],'field3':['objects','pool','combat']} if len(cs)==36 else {}
 pairs=[('i','base'),('t','base'),('base','C')] if test=='suite' else [('i','base'),('t','base')] if test.startswith('suite') else [('ri','base'),('rt','base')] if test.startswith('rev') else [('f','base')] if test.startswith('field') else [('t','base')] if test in ('confirm','holdout') else [('1','0'),('2','0'),('3','0')] if test=='float' else [('1','0'),('2','0'),('2','1')]
 def score(r,h):return (r[h+'a']+r[h+'b'])/2 if h!='C' else (r['C']+r['C2'])/2
 with open(test+'-summary.csv','w') as f:
  w=csv.writer(f); w.writerow('case pair median mean batch1 batch2 batch3 batch4 batch5 batch6'.split())
  for a,b in pairs+[(b+'b',b+'a') for b in sorted({b for a,b in pairs if b!='C'})]:
   out={}
   for c in cs:
    vs=collections.defaultdict(list)
    for (cc,j,r),d in rows.items():
     if c==cc:vs[j].append(d[a]-d[b] if a in names else score(d,a)-score(d,b))
    vals=sum(vs.values(),[])
    out[c]=[st.median(vals),st.mean(vals)]+[st.median(z) for z in vs.values()]
   for g,items in groups.items():out[g]=[st.mean(z) for z in zip(*(out[c] for c in items))]
   for c,row in out.items():w.writerow([c,a+'/'+b,*[round(100*math.expm1(t),2) for t in row]])

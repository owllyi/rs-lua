from pathlib import Path
import csv, json, collections, statistics as st
a=Path.cwd()
def read(p):
    with open(p) as f: return list(csv.DictReader(f))
def ratios(group,ref,role):
    return {(r['name'],r['batch']):float(r['ratio']) for r in read('data/'+group+('/cases-' if group=='recheck' else '/')+'vs-'+ref+'.csv') if r['host']==role and r['level']=='case'}
hits=collections.Counter()
for r in read('data/calls.csv'):hits[r['case']]+=int(r['calls_per_seed17'])*int(r['experimental_route'])
for group in ('suite','recheck'):
    if group=='recheck' and not Path('data/recheck/cases-vs-C.csv').exists():continue
    b=ratios(group,'C','main')
    s=ratios(group,'main','static')
    on=ratios(group,'off','on')
    repeat=ratios(group,'main','repeat')
    with open(f'data/{group}-cases.csv','w') as f:
        w=csv.writer(f);w.writerow('case hits_seed17 main_C static_main static0 static1 on_off on0 on1 repeat_main repeat0 repeat1'.split())
        for name,batch in s:
            if batch!='all':continue
            row=[name,hits[name]]+[round(r[name,ba],5) for r,ba in [(b,batch),(s,batch),(s,'0'),(s,'1'),(on,batch),(on,'0'),(on,'1'),(repeat,batch),(repeat,'0'),(repeat,'1')]]
            w.writerow(row)
    for test in ('hits','others'):
        ns=[n for n,batch in b if batch=='all' and (hits[n]>0)==(test=='hits')]
        if ns:print(group,test,len(ns),'unweighted by case (diagnostic only)',*[round(st.geometric_mean(r[n,'all'] for n in ns),4) for r in (s,on,repeat)])

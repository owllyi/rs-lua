from run import *
import re,collections,tempfile
os.sched_setaffinity(0,{1})
root=os.environ['VG_ROOT']
os.environ['VALGRIND_LIB']=root+'/libexec/valgrind'
with tempfile.NamedTemporaryFile() as tmp,open('modes-ir.csv','w') as s:
 w=csv.writer(s);w.writerow(['case','host','symbol','short','long','slope'])
 for k in ['zero','lua','native','abs','global','each','batch']:
  for h in ['full','rust-api']:
   pair=[]
   for n in [104,8104]:
    subprocess.check_output([root+'/bin/valgrind','-q','--tool=callgrind','--callgrind-out-file='+tmp.name,'/tmp/v61host/'+h,k,str(n)])
    data=subprocess.check_output([root+'/bin/callgrind_annotate','--threshold=100','--auto=no',tmp.name],text=True)
    a=collections.Counter()
    for row in data.splitlines():
     m=re.match(r'\s*([\d,]+)\s+\([^)]*\)\s+(.*)',row)
     if m:a[m[2].split(' [')[0]]+=int(m[1].replace(',',''))
    assert a['PROGRAM TOTALS']
    pair.append(a)
   x,y=pair
   for f in sorted(set(x)|set(y)):
    w.writerow([k,h,f,x[f],y[f],(y[f]-x[f])/8000])
   s.flush()

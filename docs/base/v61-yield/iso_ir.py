from run import *
import tempfile,re
root=os.environ['VG_ROOT']
os.environ['VALGRIND_LIB']=root+'/libexec/valgrind'
os.sched_setaffinity(0,{1})
with tempfile.NamedTemporaryFile() as tmp,open('iso-ir.csv','w') as s:
 w=csv.writer(s);w.writerow('case role short long slope'.split())
 for k in ['zero','global','each','batch','many','lua']:
  for h in ['on','off']:
   a=[]
   for n in [104,8104]:
    env=dict(os.environ)
    if h=='on':env['DIRECT']='1'
    subprocess.check_output([root+'/bin/valgrind','-q','--tool=callgrind','--callgrind-out-file='+tmp.name,'/tmp/v61host/iso',k,str(n)],env=env)
    a.append(int(re.search('^summary: (\\d+)',open(tmp.name).read(),re.M)[1]))
   w.writerow([k,h,*a,(a[1]-a[0])/8000])

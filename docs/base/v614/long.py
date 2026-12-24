"""Run identical official bytecode with CPU affinity and interleaved hosts."""
import random,subprocess,sys,csv
luac,*args=sys.argv[1:]
hosts=dict(zip(['C','before','common','combined'],args,strict=True))
hosts['repeat']=hosts['common']
cases={'add':'for i=1,2000000 do s=s+i end',
       'empty':'for i=1,3000000 do end',
       'add4':'for i=1,4000000 do s=s+i s=s+i s=s+i s=s+i end',
       'update':'for i=1,900000 do t.e=i end s=t.e',
       'read':'for i=1,1100000 do s=s+t[1] end',
       'matrix':'for rep=1,640 do for i=1,16 do for j=1,16 do local v=0 for k=1,16 do v=v+m[i][k]*m[k][j] end s=s+v*(i+j) end end end'}
init='local m={} for i=1,16 do m[i]={} for j=1,16 do m[i][j]=(i*j+17)%17 end end '
def compile_case(k):
    code=(init if k=='matrix' else '')+'local s,t=0,{1,e=2} local start=os.clock() '+cases[k]+' print(os.clock()-start,s)'
    return subprocess.check_output([luac,'-o','-','-'],input=code.encode())
cases={k:cases[k] for k in ('add4','matrix')}
programs={k:compile_case(k) for k in cases}
rng=random.Random(613)
checks={}
with open('long.csv','w') as f:
    w=csv.writer(f,lineterminator='\n')
    w.writerow(['cpu','round','case','host','seconds','checksum'])
    for cpu in (2,3):
        for i in range(16):
            for k in rng.sample(list(cases),len(cases)):
                for h in rng.sample(list(hosts),len(hosts)):
                    t,s=subprocess.check_output(['taskset','-c',str(cpu),hosts[h],'-E','-'],input=programs[k]).decode().split()
                    assert checks.setdefault(k,s)==s and float(t)>0
                    w.writerow([cpu,i,k,h,t,s])
            f.flush()

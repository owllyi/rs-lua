import csv, pathlib, random, re, subprocess, sys, tempfile
hosts=dict(zip(['C','V6','fetch','patch'],sys.argv[1:],strict=True))
cases={'array':('{1}','t[1]=i','t[1]'),'single':('{a=1}','t.a=i','t.a')}
for name,keys in [('split','abcd'),('chain','aeim')]:
    table='{'+','.join(k+'=1' for k in keys)+'}'
    for k in keys:
        cases[name+k]=(table,'t.'+k+'=i','t.'+k)
def run(host,key,width,n,cg=None):
    table,op,field=cases[key]
    src=f"""local t={table}
collectgarbage('stop')
local start=os.clock()
for i=1,{n} do {' '.join([op]*width)} end
local dt=os.clock()-start
assert({field}=={n})
print(dt)"""
    cmd=[hosts[host],'-E','-']
    if cg: cmd=['valgrind','-q','--tool=callgrind','--callgrind-out-file='+str(cg)]+cmd
    dt=float(subprocess.check_output(cmd,input=src,text=True))
    if not cg: return dt*1e9/n/width
    total=int(cg.read_text().split('summary: ')[1].split()[0])
    s=subprocess.check_output(['callgrind_annotate','--auto=no','--threshold=100',str(cg)],text=True)
    return [total]+[sum(int(x.replace(',','')) for x in re.findall(r'^ *([\d,]+) .*?'+fn+r' ',s,re.M)) for fn in ('luaV_execute','write_slot','raw_equal','::main','luaH_psetshortstr')]
with tempfile.TemporaryDirectory() as d,open('ir.csv','w') as f:
    w=csv.writer(f,lineterminator='\n')
    w.writerow('host case total vm slot equal hash cshort'.split())
    for key in cases:
        for host in hosts:
            a,b=[run(host,key,width,8192,pathlib.Path(d)/'cg') for width in [1,9]]
            w.writerow([host,key,*[round((y-x)/65536,2) for x,y in zip(a,b)]])
            f.flush()
rng=random.Random(618)
with open('time.csv','w') as f:
    w=csv.writer(f,lineterminator='\n')
    w.writerow(['round','host','case','ns'])
    for r in range(9):
        for key in rng.sample(list(cases),len(cases)):
            for host in rng.sample(list(hosts),4):
                w.writerow([r,host,key,run(host,key,8,150000)])

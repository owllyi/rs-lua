"""Compile all inputs with official luac, then count in separate processes."""
import csv,os,sys,subprocess as sp,tempfile
from pathlib import Path
hosts={h:Path(os.environ[h]) for h in ('C','V','R')}
bench=Path(sys.argv[1])
out=csv.writer(sys.stdout)
out.writerow(['case','host','size','Ir','checksum'])
with tempfile.TemporaryDirectory() as tmp:
    root=Path(tmp)
    def run(k,src,n):
        binary=root/'case.bin'
        sp.run([hosts['C'].with_name('luac'),'-s','-o',binary,'-'],input=src,text=True,check=True)
        listing=sp.check_output([hosts['C'].with_name('luac'),'-l','-p',binary],text=True)
        if k.isupper() and listing.split('FORPREP')[-1].split('FORLOOP')[0].count('\t'+k+' ')!=8:
            raise ValueError(listing[:500])
        checks=set()
        for h,path in hosts.items():
            cg=root/'probe.cg'
            result=sp.check_output(['valgrind','--quiet','--tool=callgrind','--callgrind-out-file='+str(cg),path,binary,str(n)],timeout=90)
            checks.add(result)
            if len(checks)!=1:raise ValueError((k,checks))
            ir=next(int(s.split()[1]) for s in cg.read_text().splitlines() if s.startswith('totals:'))
            out.writerow([k,h,n,ir,result.decode().strip()])
            sys.stdout.flush()
    for k,expr in [('ADDI','a=a-6'),('MODK','a=i%13'),('MULK','x=x*0.99999999'),('ADD','x=x+y'),('GETFIELD','a=t.v'),('SETFIELD','t.v=a')]:
        src='local a,x,y,t=1,0.5,0.25,{v=1}; for i=1,tonumber(arg[1]) do '+(expr+';')*8+' end; print(a,x,t.v)'
        for n in (10000,20000):run(k,src,n)
    for k in ('loops','nbody','fib'):
        text=(bench/(k+'.lua')).read_text()
        for n in (1,2):
            src=text.replace('30000000',str(6000*n)).replace('5000000',str(1000*n)).replace('500000 do',str(100*n)+' do').replace('fib(35)',f'fib({17+n})')
            if text==src:raise ValueError(k)
            run(k,src,n)

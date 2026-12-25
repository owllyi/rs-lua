import sys,csv,subprocess,re,tempfile
from collections import Counter
from pathlib import Path
sys.path.insert(0,'../v632')
from cg import sample
luac,*bins=sys.argv[1:]
suite=Path('../../../benchmarks/lua-suite/cases.lua').read_text()
suite=suite.replace('for _,y in ipairs{x+32,x-32,x+1,x-1} do','local neighbors={x+32,x-32,x+1,x-1} for k=1,4 do local y=neighbors[k]')
with tempfile.TemporaryDirectory() as tmp,open('audit.csv','w') as f:
    w=csv.writer(f,lineterminator='\n')
    w.writerow(['host','Ir','rsp','other_mem','branch','rest','dispatch'])
    for h,exe in zip(['V6','trial'],bins,strict=True):
        asm={}
        for line in subprocess.check_output(['objdump','-d','--no-show-raw-insn',exe],text=True).splitlines():
            m=re.match(r'\s*([a-f0-9]+):\s+(.+)',line)
            if m:asm[int(m[1],16)]=m[2]
        samples=[]
        for n in [0,7]:
            bc=subprocess.check_output([luac,'-s','-o','-','-'],input=(f"local case,reps='path',{n}\n"+suite).encode())
            a,t,r=sample(exe,bc,Path(tmp)/'cg')
            assert r.split()[:2]==subprocess.check_output([str(Path(luac).with_name('lua')),'-E','-'],input=bc).split()[:2]
            samples.append(a)
        samples[1].subtract(samples[0])
        c=Counter()
        stack=Counter()
        for (fn,addr),k in samples[1].items():
            if fn!='luaV_execute' or not k:continue
            x=asm[addr]
            cat=2 if x.startswith(('j','call','ret')) else 3 if x.startswith('lea') else 0 if '%rsp)' in x else 1 if '(' in x else 3
            c[cat]+=k
            if cat==0: stack[x]+=k
            if x.startswith('jmp') and '*' in x:c[4]+=k
        for addr in ([0xb8e18,0xb8e35] if h=="V6" else [0xb9218,0xb923b]):
            print(h,hex(addr),round(samples[1]["luaV_execute",addr]/7,2),asm[addr].split(" <")[0])
        for x,k in stack.most_common(8):print(h,round(k/7,2),x.split(" <")[0])
        w.writerow([h,round(sum(c[i] for i in range(4))/7,2),*[round(c[i]/7,2) for i in range(5)]])

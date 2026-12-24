"""Check the complete VM disassembly, including relative branch targets."""
import subprocess,sys,re,csv,hashlib
from pathlib import Path
root=Path(sys.argv[1])
def inspect(path):
    lines=subprocess.check_output(['nm','-S',path],text=True).splitlines()
    line,=[l for l in lines if 'luaV_execute' in l]
    a,size=[int(n,16) for n in line.split()[:2]]
    raw=subprocess.check_output(['objdump','-d','--no-show-raw-insn','--start-address='+hex(a),
        '--stop-address='+hex(a+size),path],text=True)
    norm=[]
    for l in raw.splitlines():
        m=re.match(r'\s*([0-9a-f]+):\s+(.+)',l)
        if not m: continue
        s=m[2].split('#')[0].strip()
        s=re.sub(r'-?0x[0-9a-f]+\(%rip\)','disp(%rip)',s)
        s=re.sub(r'\b([0-9a-f]+) <.*>',lambda x:str(int(x[1],16)-a) if a<=int(x[1],16)<a+size else x[0].split('<')[1].split('>')[0].split('+')[0],s)
        norm.append(str(int(m[1],16)-a)+' '+s)
    return a,size,hashlib.sha256('\n'.join(norm).encode()).hexdigest()
w=csv.writer(sys.stdout,lineterminator='\n')
w.writerow(['name','address','size','vm_hash','binary_hash'])
for name in sys.argv[2:]:
    for f in sorted((f for f in root.glob(name+'-*') if not f.suffix),key=lambda p:int(p.name.split('-')[1])):
        a,n,h=inspect(f)
        w.writerow([f.name,hex(a),n,h,hashlib.sha256(f.read_bytes()).hexdigest()])

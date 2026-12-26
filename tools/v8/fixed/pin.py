"""Re-link local trusted LLD captures into shared function slots."""
from pathlib import Path
import collections,os,re,subprocess as sp,tarfile,tempfile
root=Path(os.environ['D'])
cells=('base','cache','pre')
def run(*args,**kw):
    return sp.check_output(args,text=True,**kw)
lld=Path(run('rustc','--print','sysroot').strip())/'lib/rustlib/x86_64-unknown-linux-gnu/bin/rust-lld'
slots={}
for h in cells:
    used=collections.Counter()
    for line in (root/f'{h}.map').read_text().splitlines():
        if ':(.text.' not in line: continue
        addr,_,size,align=line.split()[:4]
        name=line.split(':(')[-1][:-1]
        if not re.fullmatch(r'[.a-zA-Z_0-9$]+',name):continue
        name=re.sub(r'\.llvm\.\d+$','.llvm.*',name)
        data=slots.setdefault(name,[int(addr,16),0,1])
        used[name]=((used[name]+int(align)-1)//int(align))*int(align)+int(size,16)
        data[1]=max(data[1],used[name])
        data[2]=max(data[2],int(align))
vm,=[k for k in slots if k.endswith('12luaV_execute')]
assert slots.pop(vm)[1]<0x7000-32
for phase in (0,32):
    rows=['SECTIONS { .fixed 0x50000 : {',f'. += {phase}; *({vm})', '. = 0x57000; *(.text)']
    pos=0x5b000
    for name,(addr,size,align) in slots.items():
        step=max(64,align)
        pos+=(addr-pos)%step
        rows.append(f'. = {pos:#x}; *({name})')
        pos+=size
    rows.append('} } INSERT BEFORE .init;')
    if os.environ.get("PIN_TABLE") == "1":
        table = vm.replace(".text.", ".rodata.", 1)
        rows.insert(0, "SECTIONS { .dispatch 0x1e000 : { *("+table+") } } INSERT BEFORE .rodata;")
    (root/f'{phase}.ld').write_text('\n'.join(rows))
for h in cells:
    with tempfile.TemporaryDirectory(dir=root) as tmp:
        with tarfile.open(root/f'{h}.tar.gz') as tar:tar.extractall(tmp,filter='data')
        work=Path(tmp)/h
        def link(*args):
            sp.run([lld,'-flavor','gnu','@response.txt',*args],cwd=work,check=True)
        link()
        if (work/'lua').read_bytes()!=(root/f'{h}-default').read_bytes():
            raise ValueError('LLD replay mismatch')
        for phase in (0,32):
            script=work/'fixed.ld'
            script.write_bytes((root/f'{phase}.ld').read_bytes())
            link('-T','fixed.ld')
            (work/'lua').replace(root/f'{h}-{phase}')

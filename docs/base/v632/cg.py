from collections import Counter
import subprocess
def sample(exe,bc,path):
    result=subprocess.check_output(['valgrind','-q','--tool=callgrind','--dump-instr=yes',
        '--compress-pos=no','--compress-strings=no','--callgrind-out-file='+str(path),exe,'-E','-'],input=bc)
    data=path.read_text()
    counts=Counter()
    skip=False
    for line in data.splitlines():
        if line.startswith('fn='):
            fn=line[3:].split("'")[0].split('::')[-1]
        if line.startswith('0x'):
            if not skip:
                addr,_,n=line.split()
                counts[fn,int(addr,16)]+=int(n)
            skip=False
        if line.startswith('calls='):
            skip=True
    return counts,int(data.split('summary: ')[1].split()[0]),result

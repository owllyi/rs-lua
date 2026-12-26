"""From repository root: python3 tools/v8/r0/measure.py WORK LUA551 [valgrind]"""
import os, sys, csv, hashlib
from collections import Counter
from pathlib import Path
d,c=map(Path,sys.argv[1:3])
s=Path('benchmarks/lua-suite')
sys.path.insert(0,str(s))
from run import SOURCE
base=d/'base'
assert hashlib.sha256(base.read_bytes()).hexdigest()=='df1bd5dec6879de792fd2745b456a54f0a91e9e6231be27056fff26909137c92'
reps=int(os.environ.get('REPS',2))
from inputs import workloads, run as invoke_case
cases=workloads(SOURCE,reps)
def run(exe,k,*prefix):
    return invoke_case(cases,exe,k,*prefix)
def ir(k):
    path=d/'tmp.cg'
    out,_=run(base,k,sys.argv[3],'--tool=callgrind','--dump-instr=yes','--compress-pos=no','--callgrind-out-file='+str(path))
    assert out==run(base,k)[0]
    a=Counter()
    skip=False
    for line in path.read_text().splitlines():
        if line.startswith('calls='):skip=True
        if line.startswith('0x'):
            if not skip:a[line.split()[0]]+=int(line.split()[2])
            skip=False
        if line.startswith('totals:'):total=int(line.split()[1])
    return dict(Ir=total,dispatch=a['0xbdd75'],slow=a['0xbdc98'],**{i:a['0x'+i] for i in 'bfd48 c0e73 c225f c3790'.split()})
if len(sys.argv)>3:
    w=None
    for k in cases:
        row=dict(case=k,**ir(k))
        if w is None:
            w=csv.DictWriter(sys.stdout,list(row),lineterminator='\n');w.writeheader()
        w.writerow(row);sys.stdout.flush()
    sys.exit()
import math
def observe(log):
    cnt=Counter()
    hist=[[],[]]
    size=[0,0]
    def cut(j):
        if size[j]:hist[j].append(size[j])
        size[j]=0
    prev=None
    edges=Counter()
    numeric=False
    blocked=False
    for line in log.splitlines():
        t,*args=line.split()
        cnt[t]+=1
        if t=='F':
            cut(0);cut(1)
            prev=None
            numeric=False
        elif t=='O':
            op,event=map(int,args)
            blocked=bool(event)
            numeric=False
            if blocked:
                cut(0);cut(1)
                cnt['outside']+=1
                prev=None
            else:
                if prev is not None:edges[prev,op]+=1
                prev=op
                size[0]+=1
                size[1]+=1
            if op in (58,59,62,63,64,65):cnt['order']+=1
        elif t=='R':
            cut(0)
            prev=None
            if not numeric:cut(1)
        elif t=='N':
            numeric=not blocked
        elif t=='S':cnt[str(op)+'_'+args[0]]+=1
        elif t=='B' and size[0]>1:cnt['repeat']+=1
        else:assert t in 'BWPMXJT'
    cut(0);cut(1)
    out={k:cnt[k] for k in 'O outside F R W P B repeat M X J T order N 16_1 16_0 17_1 17_0 18_1 18_0'.split()}
    for j,h in enumerate(hist):
        h.sort()
        assert sum(h)+cnt['outside']==cnt['O']
        for name,value in zip(['segments','p50','p95','covered'],[len(h),h[math.ceil(.5*len(h))-1],h[math.ceil(.95*len(h))-1],sum(x for x in h if x>=2)]):
            out[name+str(j)]=value
    assert sum(edges.values())==cnt['O']-cnt['outside']-len(hist[0])
    out['top_edges']=' '.join(f'{a}-{b}={v}' for (a,b),v in edges.most_common(3))
    return out
w=None
for k in cases:
    result,log=run(d/'target/release/lua',k)
    assert result==run(c,k)[0]==run(base,k)[0],k
    row=dict(case=k,**observe(log))
    if w is None:
        w=csv.DictWriter(sys.stdout,list(row),lineterminator='\n');w.writeheader()
    w.writerow(row);sys.stdout.flush()

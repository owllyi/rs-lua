"""Linux diagnostic: prebuilt tables, common Lua 5.5.1 chunks, no VM edits."""
import collections, csv, os, random, subprocess as sp, sys
from pathlib import Path

luac, official, full, out, group, mode, *paired = sys.argv[1:]
root = Path(out)
hosts = {'c': official, 'rs': full}
iters = dict(index="for i=1,128 do local v=t[i]",
             builtin="for i,v in f,t,0 do",
             custom="for i,v in step,t,0 do",
             explicit="for j=1,128 do local i,v=f(t,j-1)",
             manual="for j=1,128 do local i,v=step(t,j-1)")
fields = dict(empty="", move="v=i", get="v=t.id", dyn="v=t[k]",
              array="v=t[1]", set="t.id=i", put="t[k]=i", store="t[1]=i",
              miss="v=t.nope")
cases = iters if group=='iter' else fields
if len(paired) == 2 and group == 'fields':
    hosts = dict(c=official, a=full, inline=paired[0], split=paired[1])
    cases = ['set','put','store','get']
elif paired:
    i, f, both = paired
    hosts = dict(c=official, a=full, i=i, f=f, b=both)
    cases = ['builtin','custom','explicit'] if group=='iter' else ['set','get','store','put']

def chunk(name, count):
    if group=='iter':
        setup="""local t={}
for i=1,128 do t[i]=i end
local f=ipairs(t)
local function step(a,i)
 i=i+1
 local v=a[i]
 if v~=nil then return i,v end
end"""
        body=iters[name]+" s=s+v end"
        result="s"
    else:
        setup="local t={1,id=1} local k='id' local v=0"
        body="for i=1,128 do "+fields[name]+" end"
        result="v or -1,t.id,t[1]"
    return f"""{setup}
local s=0
local start=os.clock()
for outer=1,{count} do {body} end
local sec=os.clock()-start
print({result},string.format("%.6f",sec))
"""

count = 80 if mode=='trace' else (14000 if group=='iter' else 50000)
for name in cases:
    sp.run([luac,'-s','-o',root/(name+'.luac'),'-'],input=chunk(name,count),
           text=True,check=True)
writer=csv.writer(sys.stdout)
for cpu in ([1] if mode=='trace' else [1,2]):
    os.sched_setaffinity(0,{cpu})
    for j in range(1 if mode=='trace' else 8):
        order=list(cases)
        random.Random(950+j).shuffle(order)
        for name in order:
            for h in list(hosts)[::1 if j%2 else -1]:
                cmd=[hosts[h],'-E',root/(name+'.luac')]
                path=root/'one.cg'
                if mode=='trace':
                    cmd=['valgrind','-q','--tool=callgrind','--compress-pos=no',
                         '--compress-strings=no','--dump-instr=yes',
                         '--callgrind-out-file='+str(path),*cmd]
                *check,t=sp.check_output(cmd,text=True,timeout=60).split()
                if group=='iter':
                    assert check==[str(count*8256)]
                else:
                    expect=dict(move=128,get=1,dyn=1,array=1,miss=-1)
                    assert check==list(map(str,[expect.get(name,0),
                        128 if name in ('set','put') else 1,128 if name=='store' else 1]))
                if mode=='trace':
                    freq=collections.Counter()
                    skip=False
                    for line in path.read_text().splitlines():
                        if line.startswith('fn='):fn=line[3:]
                        if line.startswith('calls='):skip=True
                        if line.startswith('0x'):
                            hits=int(line.split()[-1])
                            if not skip and hits>=9900:freq[fn]+=hits
                            skip=False
                    t=sum(freq.values())/(128*count)
                    print(name,h,[(k,round(v/(128*count),2)) for k,v in freq.most_common()],file=sys.stderr)
                    if name in ('builtin','set','get'):
                        import gzip
                        (root/(name+h+'.gz')).write_bytes(gzip.compress(path.read_bytes()))
                writer.writerow([cpu,j,name,h,t])
                sys.stdout.flush()

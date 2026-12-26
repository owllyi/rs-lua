"""Run on trusted local Linux binaries. All three hosts consume identical Lua 5.5 chunks."""
import csv
import os
from pathlib import Path
import random
import resource
import subprocess as sp
import sys

# Millions of iterations, setup, body, checksum expression.
cases = {
    'E0': (5, '', '', 'x'),
    'E1': (3, '', 'x=i', 'x'),
    'E2': (3, '', 'x=x+1', 'x'),
    'E3': (3, 'x=1.5', 'x=x+0.25', 'x'),
    'E4': (2, 'x=1.5', 'x=x*0.97+0.25', 'math.floor(x*1e6)'),
    'E5': (2, '', 'x=x+i%13', 'x'),
    'E6': (1, 'x=1.5', 'x=x+(i%13-6)*0.01', 'math.floor(x*1e6)'),
    'E7': (.7, 'x=17.5 local v=0.25', 'v=v*0.97+(i%13-6)*0.01 x=x+v', 'math.floor(x*1e6)'),
    'move8': (.7, 'local y=0', 'x=i y=x '+ 'x=y y=x '*3, 'y'),
    'add8': (.6, '', 'x=x+1 '*8, 'x'),
    'array': (1.6, 'local t={1}', 'x=t[1] t[1]=x+1', 't[1]'),
    'field': (1.6, 'local t={v=1}', 'x=t.v t.v=x+1', 't.v'),
    'new': (.18, '', 'local t={v=i} x=t.v', 'x'),
    'lua': (.9, 'local function f(a) return a end', 'x=f(i)', 'x'),
    'builtin': (.9, 'local f=type', 'x=f(i)', 'x'),
    'protected': (.45, 'local function f() end', 'x=pcall(f)', 'x'),
    'error': (.1, 'local function f() error(1,0) end', 'x=pcall(f)', 'x'),
    'reentry': (.1, 'local function f(a) return a end', 'x=string.gsub("a",".",f)', 'x'),
}


def prepare(luac):
    for name, (_, setup, body, result) in cases.items():
        src = ('local n=tonumber(arg[1]) local x=0 '+setup+'\n'
               'for i=1,n do '+body+' end\nprint('+result+')\n')
        Path(name+'.lua').write_text(src)
        sp.run([luac, '-s', '-o', name+'.bin', name+'.lua'], check=True)
        Path(name+'.txt').write_bytes(sp.check_output([luac, '-l', '-p', name+'.bin']))


def cpu():
    r = resource.getrusage(resource.RUSAGE_CHILDREN)
    return r.ru_utime + r.ru_stime


def run(hosts, mode):
    rng = random.Random(712)
    out = csv.writer(sys.stdout)
    out.writerow(['cpu','round','case','host','n','seconds','result'])
    checks = {}
    timing = mode != 'count'
    long = mode == 'long'
    # Target >=50 ms at N on the fastest observed interpreter.
    sizes = dict(E0=17000000, E1=13000000, E2=13000000, E3=11000000,
                 E4=8000000, E5=7500000, E6=4200000, E7=3500000,
                 move8=4300000, add8=3000000, array=6000000, field=4500000,
                 new=1500000, lua=4000000, builtin=3000000, protected=1500000,
                 error=500000, reentry=500000)
    if timing:
        hosts['repeat'] = hosts['V6']
    for core in ([2, 3] if timing else [1]):
        os.sched_setaffinity(0, {core})
        for i in (range(-1, 20 if long else 10) if timing else [0]):
            for name in rng.sample(list(cases), len(cases)):
                n = int(cases[name][0]*1e6) if timing else 10000
                if long:
                    n = sizes[name]
                for h, k in rng.sample([(h,k) for h in hosts for k in (n,2*n)], 2*len(hosts)):
                    args = [hosts[h], name+'.bin', str(k)]
                    if not timing:
                        args = ['valgrind','--quiet','--tool=callgrind','--cache-sim=yes',
                                '--branch-sim=yes','--dump-instr=yes',
                                f'--callgrind-out-file={name}-{h}-{k}.cg',*args]
                    t = cpu()
                    p = sp.run(args, capture_output=True, timeout=60, check=True)
                    elapsed = cpu()-t
                    if p.stdout != checks.setdefault((name,k),p.stdout) or (timing and p.stderr):
                        raise ValueError((args,p.stdout,p.stderr[:200]))
                    out.writerow([core,i,name,h,k,elapsed,p.stdout.decode().strip()])
                sys.stdout.flush()


if __name__ == '__main__':
    mode, luac, c, v, r = sys.argv[1:]
    if mode == 'prepare':
        prepare(luac)
    elif mode in ('count','time','long'):
        run(dict(C=c,V6=v,R=r), mode)

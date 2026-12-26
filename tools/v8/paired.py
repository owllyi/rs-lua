"""Paired per-case and group intervals. First run with --test P0_DIR."""
from pathlib import Path
import csv, sys, subprocess
import numpy as np

suite = Path(__file__).resolve().parents[2]/'benchmarks/lua-suite'
sys.path.insert(0,str(suite))
from run import GROUPS, LIBS, EXTRA, digest
from report import read


def validate(m):
    base = {c:g for g,s in GROUPS.items() for c in s.split()}
    if m['fixtures']:
        if set(m['fixtures']) != set(LIBS|EXTRA):
            raise ValueError('libraries')
        base.update(dict.fromkeys(m['fixtures'],'libraries'))
    if 'stress' in m['cases'].values():
        base.update(dict.fromkeys('small hot wide skew'.split(),'stress'))
    if m['cases']!=base or m['rounds']<10 or len(m['cpus'])<2:
        raise ValueError('grid')
    if m['runner']!=digest(suite/'run.py') or m['source']!=digest(suite/'cases.lua'):
        raise ValueError('revision')
    for h in ['V6']+(['X'] if 'X' in m['hosts'] else []):
        if m['hosts'].get(h+'r')!=m['hosts'][h]:
            raise ValueError('repeat')


def scores(x,cases):
    v=np.log(np.median(x,axis=-1))
    out={('case',c):v[...,i] for i,c in enumerate(cases)}
    for g in sorted(set(cases.values())):
        out['group',g]=v[..., [k==g for k in cases.values()]].mean(-1)
    core=[out['group',g] for g in GROUPS]
    out['total','core']=np.mean(core,axis=0)
    if ('group','libraries') in out:
        out['total','extended']=np.mean(core+[out['group','libraries']],axis=0)
    return {k:np.exp(a) for k,a in out.items()}


def analyze(root,test):
    m,d=read(root)
    validate(m)
    if test:
        import tempfile, shutil
        with tempfile.TemporaryDirectory() as tmp:
            dest=Path(tmp)
            shutil.copy(root/'meta.json',dest)
            lines=(root/'time.csv').read_text().splitlines(True)
            for bad in [lines[:-1],lines+[lines[-1]]]:
                (dest/'time.csv').write_text(''.join(bad))
                try: read(dest)
                except ValueError: continue
                raise AssertionError('invalid grid accepted')
        for field in ['V6r','Xr']:
            hosts=dict(m['hosts'],X='trial',Xr='trial')
            hosts[field]='wrong'
            try: validate(dict(m,hosts=hosts))
            except ValueError: continue
            raise AssertionError('wrong binary')
        core={k:g for k,g in m['cases'].items() if g in GROUPS}
        validate(dict(m,cases=core,fixtures={}))
        assert np.isclose(scores(np.full((24,10),1.2),core)['total','core'],1.2)
    n=m['rounds']
    rng=np.random.default_rng(7001)
    pairs=[('V6','C'),('V6r','V6'),('V6','old')]
    if 'X' in m['hosts']:
        pairs += [('X','C'),('X','V6'),('X','old'),('Xr','X')]
    w=csv.writer(sys.stdout)
    w.writerow(['batch','pair','level','name','ratio','low','high'])
    for b in range(len(m['cpus'])):
        draws=rng.integers(n,size=(10000,n))
        for h,r in pairs:
            x=np.array([[d[b,i,c,h]/d[b,i,c,r] for i in range(n)] for c in m['cases']])
            v=scores(x,m['cases'])
            if test:
                raw=subprocess.check_output([sys.executable,'-B',suite/'report.py',root,'--reference',r],text=True)
                ref={(a['level'],a['name']):float(a['ratio']) for a in csv.DictReader(raw.splitlines())
                     if a['batch']==str(b) and a['host']==h}
                assert v.keys()==ref.keys() and all(abs(v[k]-ref[k])<=.0000051 for k in v)
            boot=scores(x[:,draws].transpose(1,0,2),m['cases'])
            for k in v:
                w.writerow([b,h+'/'+r,*k,v[k],*np.quantile(boot[k],[.025,.975])])


if __name__=='__main__':
    analyze(Path(sys.argv[-1]),'--test' in sys.argv)

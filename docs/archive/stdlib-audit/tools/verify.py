"""Validate the successful run and recheck the matched comparison grids."""
import csv,json,os,sys,hashlib,subprocess
from pathlib import Path
sys.path.insert(0,str(Path(os.environ['R'])/'benchmarks/lua-suite'))
import report
def rows(p):
    with open(p,newline='') as f:return list(csv.DictReader(f))
def sha(p): return hashlib.sha256(Path(p).read_bytes()).hexdigest()
for file in ['tools/route_probe.py','tools/local_probes.py','tools/summary.py']:
    compile(Path(file).read_text(),file,'exec')
for f in Path('tools').glob('*.sh'):subprocess.run(['bash','-n',f],check=True)
for p in ('data/binaries.sha256','data/diagnostic.sha256'):
    subprocess.run(['sha256sum','--check',p],check=True)
for name in ('main','switch','static','local','iter'):
    lines=Path('logs/official-'+name+'.log').read_text().splitlines()
    assert len(lines)==29 and all(' PASS.' in l for l in lines)
    print('official harness',name,len(lines))
for f,n in [('hosts',25*3),('lua-checks',24*4)]:
    r=rows('data/'+f+'.csv')
    assert len(r)==n and all(x['exit']=='0' and x['equal_to_C']=='True' for x in r)
    print(f,len(r),'matched')
r=rows('data/local/checks.csv')
assert len(r)==24 and all(x['matches']=='True' for x in r)
print('local checks',len(r),'matched')
assert not rows('data/diff.csv')
assert len(Path('data/diff-C.tsv').read_bytes().splitlines())==16692
assert len({sha('data/diff-'+role+'.tsv') for role in ('C','static','main','switch')})==1
assert all(x['sha256']==sha('data/diff-C.tsv') for x in r if x['script']=='fixtures/diff.lua')
assert sha('data/exports-c.tsv')==sha('data/exports-rs.tsv')
exps=[int(r.split('\t')[1]) for r in Path('data/exports-c.tsv').read_text().splitlines()]
print('exports',sum(exps[:-1]),'+',exps[-1],'matched')
print('differential',16692,sha('data/diff-C.tsv'))
total=0
for d,wanted in [('suite',4320),('recheck',3120),('confirm',3840)]:
    m,data=report.read(Path('data')/d)
    assert len(data)==wanted
    print(d,len(m['cases']),'cases',len(data),'timings')
    total+=wanted
for d,wanted in [('micro',5984),('local',1440)]:
    m=json.loads(Path('data/'+d+'/meta.json').read_text())
    r=rows('data/'+d+'/time.csv')
    seen=set(); checks={}
    for x in r:
        b=int(x['batch']);j=int(x['round']);c=x['case'];key=(b,j,c,x['role'])
        assert 0<=b<2 and 0<=j<m['rounds'] and int(x['count'])==m['counts'][c]
        assert float(x['ns_per_iteration'])>0 and key not in seen
        seen.add(key)
        chk=(x['warm'],x['checksum'])
        assert checks.setdefault(c,chk)==chk
    roles=m.get('hashes',m.get('programs'))
    expected={(b,j,c,h) for b in range(2) for j in range(m['rounds']) for c in m['cases'] for h in roles if d=='local' or h not in ('on','off') or c.split('.')[0] in ('control','base')}
    assert seen==expected and len(r)==wanted
    print(d,len(checks),'cases',len(r),'timings')
    total+=wanted
print('Total',total,'timings. All grids and checksums match.')

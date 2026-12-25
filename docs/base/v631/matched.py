import csv,sys,hashlib,subprocess,random,os
from pathlib import Path
from factor import compile_case,cases
root=Path(sys.argv[3]).parent
meta={r['name']:r for p in ['verify','matched-verify'] for r in csv.DictReader(open('../v629/'+p+'.csv'))}
rng=random.Random(6631)
with open('matched.csv','w') as f:
    w=csv.writer(f,lineterminator='\n')
    w.writerow(['cpu','round','case','host','seconds'])
    for row in range(8):
        for cpu in (2,3):
            os.sched_setaffinity(0,{cpu})
            for pad,shift in rng.sample([(1376,0),(1440,16),(1456,32),(1472,48)],4):
                pair=[f'V6-{pad}',f'reuse-{shift}']
                assert meta[pair[0]]['address']==meta[pair[1]]['address']
                for k in rng.sample(cases,4):
                    bc=compile_case(k,300000)
                    for h in rng.sample(pair,2):
                        if not row:
                            assert hashlib.sha256((root/h).read_bytes()).hexdigest()==meta[h]['binary_hash']
                        result,t=subprocess.check_output([root/h,'-E','-'],input=bc).split()
                        assert int(result)==8400000
                        w.writerow([cpu,row,k,h,t.decode()])
            f.flush()

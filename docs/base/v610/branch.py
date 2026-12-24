"""Measure marginal cost by adding eight identical bytecodes per iteration."""
import csv,os,subprocess,sys,tempfile,re
from pathlib import Path
c,probe,luac=sys.argv[1:4]
with tempfile.TemporaryDirectory() as tmp,open(sys.argv[4] if len(sys.argv)>4 else 'branch.csv','w') as f:
    w=csv.writer(f,lineterminator='\n')
    w.writerow(['opcode','before','after','delta'] if len(sys.argv)>4 else ['opcode','C','direct','delta'])
    p=Path(tmp)/'out'
    for op,stmt in dict(GEI='if x>=20 then x=0 end',LT='if y<x then x=0 end',EQI='if x==20 then x=0 end',TEST='if not x then x=0 end',ADD='x=x+y').items():
        values=[]
        for h in [c,probe]:
            rows=[]
            for copies in (1,9):
                code='local x,y,t=1,2,{2,e=2} for i=1,4096 do '+(stmt+' ')*copies+'end print(x,t.e,t[1])'
                bc=subprocess.check_output([luac,'-o','-','-'],input=code.encode())
                listing=subprocess.check_output([luac,'-l','-p','-'],input=bc).decode()
                body=listing.split('FORPREP')[1].split('FORLOOP')[0]
                assert len(re.findall(r'\b'+op+r'\b',body))==copies,body
                result=subprocess.check_output(['valgrind','-q','--tool=callgrind','--callgrind-out-file='+str(p),h,'-E','-'],
                    input=bc,env=dict(os.environ,PROBE_DIRECT='1'))
                assert list(map(int,result.split()))==[1+8192*copies if op=='ADD' else 1,2,2]
                rows.append(int(p.read_text().split('summary: ')[1].split()[0]))
            values.append(round((rows[1]-rows[0])/32768,2))
        w.writerow([op,*values,round(values[1]-values[0],2)])
        f.flush()

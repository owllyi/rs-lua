"""Matched update-heavy and miss-heavy controls, without Callgrind."""
import random,subprocess,csv,sys
hosts=dict(zip(['C','before','write','fields'],sys.argv[1:],strict=True))
tests={'update':'local t={e=2} for i=1,300000 do t.e=i end s=t.e',
       'insert':'for i=1,25000 do local t={} t.e=i s=s+t.e end',
       'array':'local t={2} for i=1,300000 do t[1]=i end s=t[1]',
       'read':'local t={e=2} for i=1,300000 do s=s+t.e end',
       'arithmetic':'for i=1,300000 do s=s+i end'}
tests['matrix']='for rep=1,32 do for i=1,16 do for j=1,16 do local v=0 for k=1,16 do v=v+m[i][k]*m[k][j] end s=s+v*(i+j) end end end'
rng=random.Random(612)
checks={}
with open('micro.csv','w') as f:
    w=csv.writer(f,lineterminator='\n')
    w.writerow(['round','case','host','seconds','checksum'])
    for i in range(24):
        for k in rng.sample(list(tests),len(tests)):
            code=('local m={} for i=1,16 do m[i]={} for j=1,16 do m[i][j]=(i*j+17)%17 end end ' if k=='matrix' else '')+'local s=0 local a=os.clock() '+tests[k]+' print(os.clock()-a,s)'
            for h in rng.sample(list(hosts),len(hosts)):
                time,s=subprocess.check_output([hosts[h],'-E','-'],text=True,input=code).split()
                assert checks.setdefault(k,s)==s
                w.writerow([i,k,h,time,s])
        f.flush()

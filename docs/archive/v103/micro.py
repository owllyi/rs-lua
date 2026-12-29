import os,random,subprocess,csv,statistics as st,sys
hosts={'C':os.environ['C'],**{k:'bin/'+k for k in sys.argv[2:]}}
cases={'ipairs':(1500,'for k,v in ipairs(a) do x=x+v end'),'next':(1500,'for k,v in next,a do x=x+v end'),'hash':(1000,'for k,v in next,h do x=x+v end'),'numeric':(3000,'for j=1,128 do x=x+a[j] end'),'decimal':(70000,'x=x+#tostring(i)'),'sku':(65000,'x=x+#("SKU"..(i%271))'),'pair':(95000,'x=x+#(p..q)'),'long':(40000,'x=x+#(r..r)')}
rows={};expect={}
with open('data/'+sys.argv[1]+'-micro.csv','w') as f:
 w=csv.writer(f);w.writerow('cpu round case host result seconds'.split())
 for cpu in (2,3):
  os.sched_setaffinity(0,{cpu});rng=random.Random(15+cpu)
  for i in range(10):
   for k in rng.sample(list(cases),len(cases)):
    n,body=cases[k]
    src=f"""local a,h={{}},{{}};for j=1,128 do a[j]=j;h['key'..j]=j end
local p,q,r='key','value',('a'):rep(24)
collectgarbage();local x=0;local t=os.clock()
for i=1,{n} do {body} end print(x,os.clock()-t)"""
    for h in rng.sample(list(hosts),len(hosts)):
     x,t=subprocess.check_output([hosts[h],'-E','-'],input=src,text=True).split()
     assert expect.setdefault(k,x)==x and float(t)>0
     rows[cpu,i,k,h]=float(t);w.writerow([cpu,i,k,h,x,t])
print('case',*hosts)
for k in cases:
 print(k,*[round(st.median(rows[c,i,k,h]/rows[c,i,k,'base'] for c in (2,3) for i in range(10)),4) for h in hosts])

from stats import read,groups,st,csv,math
with open('robust.csv','w') as f:
 w=csv.writer(f);w.writerow('test host group dual first second mean repeat'.split())
 for test in ['combo','combo17','combo83']:
  d=read(test)
  for h in ['t','ta','tm','tam']:
   for g,cs in groups.items():
    out=[]
    for c in cs:
     rows=[v for (x,j,r),v in d.items() if x==c]
     a=[v[h]-v['base'] for v in rows];b=[v[h]-v['repeat'] for v in rows];z=[(x+y)/2 for x,y in zip(a,b)]
     out.append([st.median(z),st.median(a),st.median(b),st.mean(z),st.median([x-y for x,y in zip(a,b)])])
    w.writerow([test,h,g,*[round(math.expm1(st.mean(v))*100,2) for v in zip(*out)]])

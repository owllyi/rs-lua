import csv
data={(k,h,int(n)):(int(ir),int(calls)) for k,h,n,ir,calls in list(csv.reader(open('coverage.csv')))[1:]}
for k in ('wide','orders','hot','combat','pool'):
    v,o=[[a-b for a,b in zip(data[k,h,8],data[k,h,1])] for h in ['V6','one']]
    print(k,v,o,'Ir %, call %',*[round((a/b-1)*100,2) for a,b in zip(o,v)])

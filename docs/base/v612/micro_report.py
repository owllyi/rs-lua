import csv,statistics
rows=list(csv.reader(open('micro.csv')))[1:]
for k in sorted(set(x[1] for x in rows)):
    c,b,w,f=[[float(x[3]) for x in rows if x[1:3]==[k,h]] for h in ('C','before','write','fields')]
    print(k,*[round(statistics.median(i/j for i,j in zip(x,y)),4)
               for x,y in [(b,c),(w,c),(f,c),(w,b),(f,b),(f,w)]])

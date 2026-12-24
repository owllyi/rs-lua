"""Compare executed VM instruction lists sorted by binary address."""
import csv,re,difflib
data=list(csv.DictReader(open('hot.csv')))
def shape(host,k):
    for row in data:
        if row['host']==host and row['loop']==k:
            s=row['asm']
            s=re.sub(r'-?0x[0-9a-f]+\(%rip\)','disp(%rip)',s)
            s=re.sub(r'^(j\w+)\s+[0-9a-f]+$',r'\1 dest',s)
            yield row['weight']+' '+s
for k in ('empty','add','add4','read'):
    a,b=[list(shape(h,k)) for h in ['common','combined']]
    print(k,len(a),len(b))
    print('\n'.join(difflib.unified_diff(a,b,n=0,lineterm='')))

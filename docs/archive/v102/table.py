import csv
def read(f):
 return {(r['level'],r['name'],r['host']):float(r['ratio']) for r in csv.DictReader(open('data/'+f+'.csv')) if r['batch']=='all'}
a,b=map(read,('vs-main','second'))
print('|项目|首批|复测|\n|---|---:|---:|')
for level,k,h in [('total','core','both'),('total','extended','both'),('total','core','repeat'),('group','stress','both')]+[key for key in a if key[0]=='case' and key[2]=='both']:
 print(f'|{k if h=="both" else "主线自比 core"}|{a[level,k,h]-1:+.2%}|{b[level,k,h]-1:+.2%}|')

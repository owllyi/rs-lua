import csv,statistics as st
for file,n,base,count in [('time.csv',500000,'empty',480),('iter.csv',384000,'numeric',240)]:
    trial,old=('B','V6') if base=='empty' else ('V6','B')
    d={(int(r['cpu']),int(r['round']),r['case'],r['host']):float(r['s'])*1e9/n
       for r in csv.DictReader(open(file))}
    assert len(d)==count
    for k in sorted({t[2] for t in d}-{base}):
        def series(x):
            return [d[c,r,k,x]-d[c,r,base,x] for c in (2,3) for r in range(10)]
        delta=[x-y for x,y in zip(series(trial),series(old))]
        noise=[abs(x-y) for x,y in zip(series('V6'),series('repeat'))]
        print(k,*[round(st.median(a),2) for a in (series('C'),series(old),series(trial),delta,delta[:10],delta[10:],noise)],sum(x<0 for x in delta))

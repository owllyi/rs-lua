import csv,statistics,sys
rows=list(csv.DictReader(open(sys.argv[1])))
keys='TableCreate GcStep TableScanSlots AllocGrowth PeakGrowth GETFIELD SETFIELD ShortUpdate WriteHashLookup WriteHashProbe WriteArrayProbe SetMiss TableIndex LuaFrame BackBarrier'.split()
print(*keys)
for name in 'pool churn combat objects orders matrix motion closure template'.split():
 print(name,*[statistics.median(int(r[k]) for r in rows if r['case']==name) for k in keys])

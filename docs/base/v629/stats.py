import csv, statistics as st
import sys
matched = len(sys.argv) > 1
rows = list(csv.DictReader(open("matched.csv" if matched else "raw.csv")))
assert len(rows) == (360 if matched else 440)
for case in ("matrix", "scheduler"):
    print(case)
    for metric in ("total", "setup", "body"):
        data = {(int(r["cpu"]), int(r["round"]), r["host"]): float(r[metric])
                for r in rows if r["case"] == case}
        def ratio(a,b,cpu=None):
            return [data[c,i,a]/data[c,i,b] for c in (2,3) if cpu in (None,c) for i in range(10)]
        pairs = [(0,0),(16,16),(32,32),(48,48),(1424,0),(0,2672)]
        if matched:
            pairs = [(1376,0),(1440,16),(1456,32),(1472,48)]
        for x,y in pairs:
            a,b = f"reuse-{y}", f"V6-{x}"
            paired = ratio(a,b)
            print(metric,x,y,*[round(st.median(v),4) for v in
                  [ratio(b,"C"),ratio(a,"C"),paired,ratio(a,b,2),ratio(a,b,3)]],
                  sum(v>1 for v in paired))

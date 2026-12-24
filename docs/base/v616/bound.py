"""Optimistic envelope across measured layouts, not a single build."""
import csv,statistics as st
from collections import defaultdict
for version in 'vfx':
    groups=defaultdict(list)
    for row in csv.DictReader(open('cases.csv')):
        if row['test']==version and row['ref']=='c' and row['group']!='stress':
            groups[row['group']].append(min(float(row['p'+str(i)]) for i in range(4)))
    print(version,round(st.geometric_mean(st.geometric_mean(g) for g in groups.values()),5))

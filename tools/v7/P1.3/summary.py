"""Validate paired estimates against the frozen suite and report long retests."""
import csv
import statistics
import sys
from pathlib import Path

root = Path(sys.argv[1])


def rows(file):
    with (root/file).open() as f:
        return list(csv.DictReader(f))


def verify():
    ref = {}
    for name in ['C','V6','old','00-0','00-7131','00-7132']:
        for row in rows(name+'.csv'):
            if row['level']=='total':
                ref[row['batch'],row['name'],row['host'],name] = float(row['ratio'])
    stats = {}
    for r in rows('stats'):
        layout, batch, pair = r['layout'],r['batch'],r['pair']
        t = tuple(float(r[k]) for k in ('ratio','low','high'))
        if '/' in pair and pair != '00/00':
            h, b = pair.split('/')
            target = b+'-'+layout if b=='00' else b
            if abs(t[0]-ref[batch,r['score'],h+'-'+layout,target]) > .000006:
                raise ValueError(r)
        if r['score']=='extended':
            stats.setdefault((batch,layout),{})[pair] = t
    if len(stats)!=6:
        raise ValueError('incomplete estimates')
    for (batch,layout),s in stats.items():
        fmt = lambda k: '%.4f [%.4f, %.4f]' % s[k]
        print('|'+str(2+int(batch))+'|'+layout+'|'+'|'.join(
              '%.4f'%s[k][0] for k in ('00/C','10/C','01/C','11/C','10/00','01/00'))+
              '|'+fmt('11/00')+'|'+fmt('interaction_C')+'|')


def retests():
    data = {}
    for r in rows('long.csv'):
        key = r['layout'], r['case'], r['host']
        slot = r['batch'], int(r['round'])
        if slot in data.setdefault(key,{}):
            raise ValueError(key)
        data[key][slot] = float(r['ms'])
    for l,c,h in sorted(data):
        if h in ('00','C','rep'):
            continue
        def ratio(k,b):
            return statistics.median(data[l,c,k][b,i]/data[l,c,'00'][b,i]
                                     for i in range(20))
        vals = [ratio(k,b) for k in (h,'rep') for b in '01']
        print('|'+l+'|'+c+'|'+h+'|'+'|'.join('%.3f'%x for x in vals)+'|')


if __name__ == '__main__':
    verify()
    print()
    retests()

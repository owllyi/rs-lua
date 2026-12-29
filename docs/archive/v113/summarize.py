import csv,statistics,math,os,sys
from pathlib import Path
sys.path.insert(0,os.environ['S'])
from report import read
m,d=read(Path('data/focus'))
with open('CALLS.md','a') as f:
 print('\n## 综合结果\n\n| 版本 | 核心及区间 | 调用目标组 | 库 | 压力 | orders | template | middleclass |\n|---|---|---|---|---|---|---|---|',file=f)
 rows={(r['role'],r['group']):r for r in csv.DictReader(open('data/paired.csv'))}
 for h in ['call','frame','resume','combo','repeat','combo-call']:
  values=[h]
  for name in 'core target libraries stress orders template middleclass'.split():
   r=rows[h,name]
   values.append(r['change_pct']+'%'+(' ['+r['low']+', '+r['high']+']' if name=='core' else ''))
  print('| '+' | '.join(values)+' |',file=f)
 print('\n## 单独调用场景\n\n每核 10 轮，目标 20 ms，每次 4096 次调用，双基线归一化。repeat 行为两份相同程序的相对差异。\n\n| 版本 | 参数齐全 | 缺参 | 多值 | 丢弃结果 |\n|---|---|---|---|---|',file=f)
 for h in ['call','frame','resume','combo','repeat']:
  vals=[]
  for c in m['cases']:
   v=statistics.median(math.log(d[b,r,c,h]/(d[b,r,c,'base'] if h=='repeat' else math.sqrt(d[b,r,c,'base']*d[b,r,c,'repeat']))) for b in range(2) for r in range(10))
   vals.append('%+.2f%%'%(100*math.expm1(v)))
  print('| '+' | '.join([h]+vals)+' |',file=f)

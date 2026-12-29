from perf import *
for suffix in ['','17','83']:
 roles={h+s:(h+suffix,0) for h in ['base','ri','rt'] for s in 'ab'}
 batch('rev'+suffix,roles,cases,[3,2],.55)

from perf import *
batch('holdout',{h+s:(h,0) for h in ['base','t'] for s in 'ab'},'closure compile config pool'.split(),[2,3,3,2,2,3],2.5)

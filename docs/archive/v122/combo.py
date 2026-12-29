from measure import *
items=list(cases)+['fp','mix']
if __name__=='__main__':
 for suffix in ('','17','83'):
  roles={h:(h+suffix,0) for h in ['base','t','ta','tm','tam']}
  roles['repeat']=('base'+suffix,0)
  batch('combo'+suffix,roles,items,[2,3] if suffix!='17' else [3,2],.68)

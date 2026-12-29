import os,sys,subprocess
sys.path.insert(0,os.environ['S'])
import run
src=run.SOURCE.split('local fn=assert(cases[case])')[0]+'''
local calls={}
local step=ipairs({})
local function hook()
 local f=debug.getinfo(2,'f').func
 calls[f]=(calls[f] or 0)+1
end
for _,k in ipairs{'motion','combat','path','hot'} do
 calls={}
 debug.sethook(hook,'c')
 cases[k](17)
 debug.sethook()
 print(k,calls[step] or 0,calls[next] or 0,calls[math.floor] or 0)
end
'''
for h in ['base','ia','switch-std','switch-move']:
 os.environ['RS_ITER']='ia'
 print(h,subprocess.check_output(['bin/'+h,'-E','-'],input=src,text=True))

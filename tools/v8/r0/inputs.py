"""Common R0 and R2 inputs, apart from timing runs."""
import subprocess as sp
from run import GROUPS

def workloads(SOURCE,reps):
    SOURCE=SOURCE.replace('os.clock()', '0.0')
    cases={k:f"local case,reps='{k}',{reps}\n"+SOURCE for g in GROUPS.values() for k in g.split()}
    for k,init,body in [
     ('E7','local x,v=17.5,0.25','v=v*0.97+(i%13-6)*0.01 x=x+v'),
     ('compare','local x=0','if x<i then x=x+1 end'),
     ('field','local x=0 local a={x=1}','a.x=i x=a.x'),
     ('array','local x=0 local a={1}','a[1]=i x=a[1]'),
     ('call','local x=0 local function f(z) return z+1 end','x=f(x)'),
     ('host','local x=0 local f=math.abs','x=f(-i)'),
     ('pairs','local x=0 local t={1,2,3,4}','for _,v in pairs(t) do x=x+v end'),
     ('miss','local x=0 local t=setmetatable({},{__newindex=function(_,k,v) x=x+v end})','t.x=i')]:
        cases[k]=init+f' for i=1,{1000*reps} do '+body+' end print(x)'
    return cases

def run(cases,exe,k,*prefix):
    r=sp.run([*prefix,exe,'-E','-'],input=cases[k],capture_output=True,text=True,check=True)
    return r.stdout.split()[:2],r.stderr

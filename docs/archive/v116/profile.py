import orders,run,subprocess,os,csv
source=run.SOURCE.split('local start=os.clock()')[0]
writer=csv.writer(open('data/profile.csv','w'))
writer.writerow(['case','kind','event','count'])
for c in run.GROUPS['steps'].split():
 s="local case='"+c+"'\n"+source+"""
return function()
 local checksum=0
 for i=1,7 do checksum=checksum+fn(17+i%7) end
 return checksum
end
"""
 p=subprocess.run([os.environ['R']+'/target/profile/release/examples/vm_profile'],input=s,text=True,capture_output=True,check=True)
 assert p.stdout.strip()==run.invoke(os.environ['LUA_SRC']+'/lua',c,7)[0][1]
 for line in p.stderr.splitlines():
  prefix,k,event,value=line.split(',')
  writer.writerow([c,k,event,value])

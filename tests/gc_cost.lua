-- Separate allocation and full-collection timings on equally sized graphs.
collectgarbage("incremental")
collectgarbage("collect")
collectgarbage("stop")
local start=os.clock()
local roots={}
for i=1,50000 do roots[i]={i,i+1,i+2,i+3} end
local built=os.clock()
collectgarbage("collect")
local live=os.clock()
assert(roots[50000][4]==50003 and #roots==50000)
roots=nil
collectgarbage("collect")
local dead=os.clock()
print(string.format("%.6f %.6f %.6f",built-start,live-built,dead-live))

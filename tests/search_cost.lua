-- Binary haystack, late hit, miss and a mandatory prefix before captures.
local s = ('ab\0\255'):rep(1024)..'Z99!'
local plain = arg[1] == 'plain'
local pat = plain and 'Z99!' or 'Z(%d+)!'
local total = 0
local start = os.clock()
for i=1,6000 do
  local a,b,v = s:find(pat,1,plain)
  assert(a==4097 and b==4100 and (plain or v=='99'))
  assert(not s:find('Y'..pat,1,plain))
  total = total + b
end
print(total, string.format('%.6f',os.clock()-start))

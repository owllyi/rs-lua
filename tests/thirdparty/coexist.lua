package.path = ''
package.cpath = arg[1]..'/?.so'
local first = require(arg[2])
local retained = first.P('x')^1
local lp, label = require('lpeg'), require('lpeglabel')
assert(getmetatable(lp.P('x')) ~= getmetatable(label.P('x')))
lp.setmaxstack(500)
label.setmaxstack(800)
local reg = debug.getregistry()
assert(reg['lpeg-maxstack']==500 and reg['lpeglabel-maxstack']==800)
for i=1,256 do
  if i%32==1 then collectgarbage(i%64==1 and 'generational' or 'incremental') end
  local a = lp.C(lp.R('09')^1)
  local b = label.P('abc') + label.T('missing')
  collectgarbage()
  assert(lp.match(a,'123a')=='123')
  local value,reason,pos = label.match(b,'x')
  assert(value==nil and reason=='missing' and pos==1)
  assert(label.match(b,'abc')==4 and first.match(retained,'xxx')==4)
end
print(arg[2], 'first: 256 shared-state cycles OK')

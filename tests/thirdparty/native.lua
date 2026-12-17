-- Run with the five modules built by build.sh. Each host loads the same files.
local root = assert(arg[1])
local function module(name, symbol)
  return assert(package.loadlib(root..'/'..name..'.so', 'luaopen_'..(symbol or name)))()
end
-- Both releases register 'lpeg-pattern'. Keep them in separate states.
local name = assert(arg[2])
assert(name=='lpeg' or name=='lpeglabel')
local lp = module(name)
local json, fs, term = module('cjson'), module('lfs'), module('term','term_core')
local function check(i)
  local token = {}
  local bad = lp.Cmt(lp.P('!'),function() error(token,0) end)
  local ok,err = pcall(lp.match,bad,'!')
  assert(not ok and err==token)
  local digits = lp.C(lp.R('09')^1)
  local capture = lp.Cmt(digits,function(_,pos,n)
    collectgarbage('step',0)
    return pos, tonumber(n)
  end)
  if name=='lpeglabel' then
    local grammar = lp.P('abc') + lp.T('missing')
    local value,reason,pos = lp.match(grammar,'bad')
    assert(value==nil and reason=='missing' and pos==1)
    assert(lp.match(grammar,'abc')==4)
  end
  local codec = json.new()
  local cycle = {}
  cycle.self = cycle
  codec.encode_max_depth(8)
  assert(not pcall(codec.encode,cycle))
  assert(not pcall(codec.decode,'[1,'))
  local data = codec.encode({n=i,s='a\0b',items={true,json.null,false}})
  local entries,handle = fs.dir('.')
  local guard <close> = handle
  assert(type(entries(handle))=='string')
  coroutine.yield(i)
  assert(lp.match(capture,tostring(i))==i)
  local decoded = codec.decode(data)
  assert(decoded.n==i and decoded.s=='a\0b' and decoded.items[2]==json.null)
  assert(decoded.items[1] and decoded.items[3]==false)
  assert(fs.attributes('.', 'mode')=='directory')
  assert(term.isatty(io.stdin)==false)
  return i
end
for i=1,256 do
  if i%32==1 then
    collectgarbage(i%64==1 and 'generational' or 'incremental')
  end
  local thread = coroutine.create(check)
  local ok,n = coroutine.resume(thread,i)
  assert(ok,n)
  assert(n==i)
  collectgarbage()
  if i%4~=0 then
    local done,v = coroutine.resume(thread)
    assert(done,v)
    assert(v==i and coroutine.status(thread)=='dead')
  end
  assert(coroutine.close(thread))
end
collectgarbage()
print('native: 256 suspended, 192 resumed, 64 cancelled')

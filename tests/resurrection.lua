-- A weak value disappears before finalization. An ephemeron must still
-- provide the finalizer with its auxiliary data and survive resurrection.
local keys = setmetatable({}, {__mode='k'})
local values = setmetatable({}, {__mode='v'})
local saved, count = nil, 0
local mt = {__gc=function(obj)
  count = count+1
  saved = obj
  assert(values[1]==nil and keys[obj].owner==obj)
  obj.checked = true
end}
local function suspend(i)
  local obj = setmetatable({id=i},mt)
  keys[obj] = {owner=obj}
  values[1] = obj
  coroutine.yield(function() return obj end)
end
local function release(i)
  local co = coroutine.create(suspend)
  local ok,get = coroutine.resume(co,i)
  assert(ok)
  collectgarbage()
  assert(get()==values[1] and get().id==i)
  assert(coroutine.close(co))
  assert(get().id==i)
end
for i=1,256 do
  collectgarbage(i%2==1 and 'generational' or 'incremental')
  release(i)
  collectgarbage()
  assert(count==i and saved and saved.checked and saved.id==i)
  collectgarbage()
  assert(keys[saved].owner==saved)
  saved=nil
  collectgarbage()
  collectgarbage()
  assert(next(keys)==nil and count==i)
end
print('resurrection OK',count)

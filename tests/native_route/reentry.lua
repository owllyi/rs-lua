local sentinel={}
for _,call in ipairs({
  function(f) table.sort({2,1},f) end,
  function(f) string.gsub('a','.',f) end,
  function(f) table.concat(setmetatable({}, {__len=f})) end,
  function(f) string.format('%s',setmetatable({},{__tostring=f})) end
}) do
 local ok,e=pcall(call,function() error(sentinel) end)
 assert(not ok and e==sentinel)
 local co=coroutine.create(function() call(function() coroutine.yield(123) end) end)
 local ok,msg=coroutine.resume(co)
 assert(not ok and msg:match('yield across') and coroutine.status(co)=='dead',tostring(msg))
 assert(table.concat({'a','b'})=='ab')
end

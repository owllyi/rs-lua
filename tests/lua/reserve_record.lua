-- Isolate table.create from insertion and repeated GC traversal.
local create = table.create
collectgarbage("stop")
local rows = create(12000)
for i=1,12000 do
  rows[i] = create(2,128)
end
assert(#rows == 12000 and next(rows[12000]) == nil)
return #rows

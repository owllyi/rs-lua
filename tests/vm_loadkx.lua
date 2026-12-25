-- 17-bit Bx ends at 131071. Force the compiler to emit LOADKX and
-- EXTRAARG for the final constants without any synthetic instruction.
local n = (1 << 17) + 2
local src = {"return {"}
for i=1,n do src[i+1] = (1000000+i).."," end
src[n+2] = "}"
local chunk = assert(load(table.concat(src), "=large_constants"))
src = nil
collectgarbage()
for _,f in ipairs{chunk,assert(load(string.dump(chunk,true)))} do
  local t = f()
  assert(#t == n)
  for i=1,n do assert(t[i] == 1000000+i) end
end

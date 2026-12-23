-- Emit deterministic records for bytewise comparison by check-base-frames.
-- Keep signed zero, integer tags and diagnostics. Ignore only NaN payloads.
local v = {math.mininteger, math.mininteger+1, -129, -65, -64, -63, -3, -1,
           0, 1, 3, 63, 64, 65, 128, math.maxinteger, -0.0, 0.0, -1.5, 1.5,
           -4.0, 3.0, 0x1p-1074, 0x1p-1022, 0x1p53, 0x1p63,
           -math.huge,math.huge,0/0}
for _,op in ipairs{"+","-","*","/","^","//","%","&","|","~","<<",">>"} do
  local f = assert(load("local x,y=...\nreturn x"..op.."y", "=matrix"))
  for i,x in ipairs(v) do
    for j,y in ipairs(v) do
      local ok,z = pcall(f,x,y)
      local repr
      if not ok then repr = z
      elseif math.type(z)=="integer" then repr = "i"..z
      elseif z~=z then repr = "nan"
      else repr = "f"..string.format("%a",z) end
      print(op,i,j,repr)
    end
  end
end

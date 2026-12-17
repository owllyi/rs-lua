local n = 0
local a = "abcd1234"
for i=1,300000 do
  local v=a..a..a..a..a..a
  n=n+#v
end
return n

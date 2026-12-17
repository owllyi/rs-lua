local function sum(n,x)
  if n == 0 then return x end
  return sum(n-1,x+n)
end
return sum(1000000,0)

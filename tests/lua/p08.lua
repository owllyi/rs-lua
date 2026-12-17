local function f(x, ...args)
  return args.n+args[1]+x
end
local sum = 0
for i=1,300000 do sum=sum+f(i,2,nil,5) end
return sum

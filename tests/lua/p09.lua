local function f(x, ...args)
  args[1]=args[1]+x
  return args.n+args[1]
end
local sum = 0
for i=1,300000 do sum=sum+f(i,2,nil,5) end
return sum

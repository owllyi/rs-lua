local function f(x,y) return y,x end
local function g(a,b,c) return b,c,a end
local function none() end
local a,b,c=f(1,2)
local t={g(5,f(3,4))}
local z=none()
return a,b,c,t[1],t[2],t[3],z,f(6,7)

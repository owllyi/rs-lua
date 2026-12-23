local function f(x) if x<0 then local a0;return a0 end return x+x end
local n=tonumber(arg[1]);if n<0 then local a0;return a0 end
collectgarbage("stop")
local g0=f;local function g1(x) local r=g0(x);return r end
local function g2(x) local r=g1(x);return r end
local function g3(x) local r=g2(x);return r end
local function g4(x) local r=g3(x);return r end
local function g5(x) local r=g4(x);return r end
local function g6(x) local r=g5(x);return r end
local function g7(x) local r=g6(x);return r end
local function g8(x) local r=g7(x);return r end
local start=os.clock();local i,s=0,0
while i<n do i=i+1;local y=g8(i);s=s+y end
local dt=os.clock()-start;assert(s==n*(n+1));print(dt,s)

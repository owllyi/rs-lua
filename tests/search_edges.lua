local inputs = {'', 'abc', 'aaab', 'b', 'x\0\255', 'Z99!', 'xZ42!', 'a-b', '[]'}
local patterns = {'', 'a', 'a?', 'a*b', 'a-b', 'a+b', 'a?b', 'a()', 'a(.*)',
  'Z(%d+)!', 'x\0\255', '\255', '^a', '$', '.', '%b[]', '%f[%a]a', '[%a]',
  ')', 'a)', 'a[', 'a%', '(', '%1', 'a%1', '^', '^^', '%%', 'a$'}
for _,s in ipairs(inputs) do
  for _,p in ipairs(patterns) do
    for _,i in ipairs{-12,0,1,2,#s+1,#s+2} do
      for _,op in ipairs{string.find,string.match} do
        for _,plain in ipairs{false,true} do
          local result=table.pack(pcall(op,s,p,i,plain))
          for j=1,result.n do
            local v=result[j]
            if type(v)=='string' then io.write(#v,':',v) else io.write(tostring(v)) end
            io.write('|')
          end
          io.write('\n')
        end
      end
    end
  end
end
-- Exercise both sides of the short-slice cutoff and overlapping candidates.
for n=0,65 do
  local src=('a'):rep(n)..'\0\255Z42!'
  assert(src:find('\0\255',1,true)==n+1)
  assert(src:find('Z%d+')==n+3)
  assert(src:match('Z(%d+)!')=='42')
  assert(src:find('aa\0',1,true)==(n>=2 and n-1 or nil))
  assert(not src:find('aaX',1,true))
  assert(src:find('a?\0')==math.max(n,1))
  assert(src:find('a*\0')==1)
  assert(src:find('a-\0')==1)
  assert(not src:find('Z%d+',n+4))
end

-- Fixed position results must agree with the general MULTRET path. Include
-- reversed ranges, negation, embedded zeroes and optional empty matches.
local function positions(s, p, i, op, plain)
  local a,b = op(s,p,i,plain)
  local expected = table.pack(op(s,p,i,plain))
  assert(a == expected[1] and b == expected[2], p)
end
for _,s in ipairs(inputs) do
  for _,atom in ipairs{'%d','%S','%z','%%','[]a]','[^]]','[z-a]','[%a%d]','[\0-\31]','[ab]'} do
    for _,prefix in ipairs{'','^'} do
      for _,suffix in ipairs{'','*','-','?','+'} do
        local p = prefix..atom..suffix
        for _,i in ipairs{math.mininteger,-1,0,1,2,#s+1,#s+2,math.maxinteger} do
          positions(s,p,i,string.find,false)
          positions(s,p,i,string.find,true)
          positions(s,p..'()',i,string.match,false)
        end
      end
    end
  end
end
assert(not pcall(function() local a = string.find('a','[') return a end))
assert(not pcall(function() local a = string.match('a','%1()') return a end))
assert(('x123'):match('%d+()', '2') == 5)

-- Hooks and suspended callers keep the observable C call boundary.
local calls={}
debug.sethook(function() calls[debug.getinfo(2,"f").func]=true end,'c')
local a,b = string.find("abc","%a+")
local c,d = string.match("abc","%a+()")
debug.sethook()
assert(calls[string.find] and calls[string.match] and a==1 and b==3 and c==4 and d==nil)
local co = coroutine.create(function()
  local n,m=string.find('ab', '[b]')
  assert(n==2 and m==2)
  coroutine.yield(1)
  local finish=string.match('ab','%a+()')
  return finish
end)
assert(select(2,coroutine.resume(co))==1)
assert(select(2,coroutine.resume(co))==3)

-- Anchored, multi-atom patterns exercise fixed and variable results.
local inputs={'', '1', '11.5', '  x,y', 'x\0y', 'a\255', 'x=00', 'a:b:c', '!!!', '[]'}
for _,s in ipairs(inputs) do
  for _,p in ipairs{'^%a%w*','^%d+%.?%d*','^%s*[,;]%s*','^%f[%w]%a+', '^%b[]', '^([a-z])%1', '^%z+$', '^.-%d+', '^%s*()','^%a?()()', '^()%d+()', '^%a%(', '^%a*%d+$', '^%s*%a[%d]*'} do
    for _,i in ipairs{1,0,-1,2,#s+1,#s+2} do
      local a,b=string.find(s,p,i)
      local va,vb=string.find(s,p,i)
      local ref=table.pack(string.find(s,p,i))
      assert(a==ref[1] and b==ref[2] and va==a and vb==b)
      local x,y=string.match(s,p..'()',i)
      local other=table.pack(string.match(s,p..'()',i))
      assert(x==other[1] and y==other[2])
    end
  end
end
local function invalid(p)
  local i,j=string.find('abc',p)
  return i,j
end
assert(not pcall(invalid,'^a['))
assert(pcall(invalid,'^x['))
assert(not pcall(invalid,'^a('))

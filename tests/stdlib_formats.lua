-- Deterministic digest of the full sequence, compared to Lua 5.5.1 under UTC.
local checksum, n = 0, 0
local function add(...)
  local s=table.concat(table.pack(...),"|")
  for i=1,#s do checksum=checksum*31 + s:byte(i) end
  n=n+1
end
for seed=1,15 do
  local s=""
  for i=1,38 do
    s=s..utf8.char(({0x2a,0x7fe,0x24af,0x1f601})[1+(i*seed+i//5)%4])
  end
  for i in utf8.codes(s) do
    for j=-39,39 do
      local a,b=utf8.offset(s,j,i)
      local c,d=utf8.offset(s,j,i-#s-1)
      assert(a==c and b==d)
      add(a or 0,b or 0)
    end
  end
end
print("offset",n,checksum)
for i=1,16 do
  for _,o in ipairs{">","<"} do
    for _,m in ipairs{0,1,5,120,126} do
      for _,sign in ipairs{"i","I"} do
        local f=o..sign..i
        local b=string.pack(f,m)
        local v,p=string.unpack(f,b)
        assert(v==m and p==i+1)
        add(b,v,p)
      end
      local f=o.."i"..i
      local b=string.pack(f,-m)
      assert(string.unpack(f,b)==-m)
      add(b)
    end
  end
end
print("binary",n,checksum)
for y=1980,2100 do
  for m=1,12 do
    local dt={year=y,month=m,day=28,hour=36,min=1}
    local t=os.time(dt)
    local t2=os.date("*t", t)
    for k,v in pairs(t2) do assert(dt[k]==v) end
    add(os.date('!%Y-%m-%d %H:%M:%S %G-%V-%u',t),t,t2.yday)
  end
end
print("calendar",n,checksum)
for _,v in ipairs{0.0,-0.0,0x1p-1022,0x1p-1032,1/3,-2.5,0x1p62,0x1p63,math.pi} do
  for _,f in ipairs{"%a","%A","%.17g","%e","%f","%q","%#.8g","%-020.8f"} do
    add(string.format(f,v))
  end
end
print("format",n,checksum)

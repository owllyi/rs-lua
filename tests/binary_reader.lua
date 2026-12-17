local source = 'local function f(x) return x+1 end; return f(41), "'..string.rep('a',2048)..'"'
for _,strip in ipairs{false,true} do
  local chunk = string.dump(assert(load(source)),strip)
  for _,width in ipairs{1,2,3,7,63,512,#chunk} do
    local offset = 1
    local function read()
      assert(offset <= #chunk, 'unexpected binary EOF callback')
      local s = chunk:sub(offset,offset+width-1)
      offset = offset+#s
      return s
    end
    local f = assert(load(read,'=chunk','b'))
    local n,s = f()
    assert(offset == #chunk+1 and n == 42 and s == string.rep('a',2048))
  end
  local called = false
  local marker = {}
  local ok,f,err = pcall(load,function()
    if called then error(marker,0) end
    called = true
    return chunk:sub(1,-2)
  end)
  assert(ok and not f and err == marker)
end

-- A host may supply more than one complete chunk in its final piece.
for _,strip in ipairs{false,true} do
  local one = string.dump(function() return 41 end,strip)
  local two = string.dump(function() return 99 end,strip)
  for _,suffix in ipairs{'tail','\0\255',two} do
    local joined = one..suffix
    assert(assert(load(joined,'=joined','b'))()==41)
    for _,split in ipairs{0,1,#one-1} do
      local calls = 0
      local f = assert(load(function()
        calls = calls+1
        if split>0 and calls==1 then return joined:sub(1,split) end
        assert(calls==(split>0 and 2 or 1))
        return joined:sub(split+1)
      end,'=stream','b'))
      assert(f()==41 and calls==(split>0 and 2 or 1))
    end
  end
  assert(not load(one:sub(1,-2),'=short','b'))
end
print('binary reader OK')

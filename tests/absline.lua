for _, gap in ipairs{1, 127, 128, 129, 1024} do
  local text = 'local n=0\n'..('n=n+1\n'):rep(300)..('\n'):rep(gap)..'return n'
  local f = assert(load(text,'=absline'))
  local copy = assert(load(string.dump(f)))
  local original = T.listabslineinfo(f)
  local restored = T.listabslineinfo(copy)
  assert(#original >= 4 and #restored == #original)
  for i,value in ipairs(original) do
    assert(restored[i] == value)
    if i > 2 then assert(value > original[i-2]) end
  end
  assert(f()==300 and copy()==300)
  print(gap,table.concat(original,','))
  local stripped = assert(load(string.dump(f,true)))
  local ok,msg = pcall(T.listabslineinfo,stripped)
  assert(not ok and msg:find('function has no debug info',1,true))
end

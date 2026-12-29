for _,k in ipairs{"_G","package","coroutine","debug","io","os","math","string","table","utf8","file"} do
  local t=k=="file" and getmetatable(io.stdout).__index or _G[k]
  local keys={}
  for key,f in pairs(t) do if type(f)=="function" then keys[#keys+1]=key end end
  table.sort(keys)
  print(k,#keys,table.concat(keys,","))
end

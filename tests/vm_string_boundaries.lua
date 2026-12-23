-- Compare byte positions, including continuation runs and embedded NULs.
-- Keep the output human-readable. Errors are recorded without path prefixes.
local function offset(text,n,pos)
  local ok,first,last=pcall(utf8.offset,text,n,pos)
  if not ok then
    assert(first:find("continuation byte",1,true) or first:find("out of bounds",1,true))
    return first:find("continuation byte",1,true) and "continuation" or "bounds"
  end
  return first,last
end
for _,n in ipairs{0,1,2,7,8,9,15,16,17,31,32,33} do
  local pad=("a"):rep(n)
  for i,text in ipairs{pad,pad.."\0a",pad.."é中"..pad,("\x80"):rep(n).."x",
                       "a"..("\x81"):rep(n).."b","\xf0\x90"..pad.."\xe0\xbf"} do
    for _,pos in ipairs{0,1,2,8,9,16,17,#text,#text+1,#text+2,-1,-#text} do
      for _,step in ipairs{math.mininteger,-33,-17,-16,-9,-8,-1,0,1,8,9,16,17,33,math.maxinteger} do
        print("offset",n,i,pos,step,offset(text,step,pos))
      end
    end
    for j,pat in ipairs{"","a","b","aa","\0","\0a","é","\x80","\xe0\xbf","aab","z",".","a*"} do
      for _,pos in ipairs{-2,0,1,2,9,16,17,#text,#text+1,#text+2} do
        print("literal",n,i,j,pos,string.find(text,pat,pos,true))
        print("find",n,i,j,pos,string.find(text,pat,pos))
      end
    end
  end
end

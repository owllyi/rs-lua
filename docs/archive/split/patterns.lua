-- Compare literal starts, nullable suffixes, anchors, invalid tails and binary data.
local count=0
local function emit(ok,v,n)
  count=count+1
  print(ok, (v:gsub(".",function(c)return ("%02x"):format(c:byte())end)),n)
end
for _,s in ipairs{"","aa","bbb","aab","ababa","%x?*+", "aa\0ab","中😀","zzzzzza","x = 7"} do
  for _,a in ipairs{"","a","ab","b","%a","%b()","^a","a+","a-","a*","a?","a()","[ab]","()","$",".","\0","中","(",")","*","?","%","["} do
    for _,z in ipairs{"","$","()","%","[","%d*","%1","?","-"} do
      for _,max in ipairs{0,1,99} do
        emit(pcall(string.gsub,s,a..z,"<%0>",max))
      end
    end
  end
end
assert(count==6480)

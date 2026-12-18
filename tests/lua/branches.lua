-- Mixed scalar checks like those used by token readers.
local tokens={"null",0,false,1.0,"value",true,0.0,"0"}
local total=0
for i=1,1500000 do
  local v=tokens[i%8+1]
  if not v then total=total+1
  elseif v=="null" then total=total+2
  elseif v==0 then total=total+3
  elseif v==1 then total=total+4
  else total=total+5 end
end
return total

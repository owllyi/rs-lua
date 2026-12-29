return function(seed)
  local function make(rate)
    local total=0
    return function(x) total=total+(x*rate)//100 return total end
  end
  local charge=make(seed)
  local s=0
  for i=1,4096 do s=s+charge(i%237) end
  return s
end

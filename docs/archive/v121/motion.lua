return function(seed)
  local x,v=seed+0.5,0.25
  for i=1,8192 do v=v*0.97+(i%13-6)*0.01 x=x+v end
  return math.floor(x*1e6)
end

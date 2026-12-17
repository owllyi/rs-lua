local function relay(f,n,...)
  if n == 0 then return f(...) end
  return relay(f,n-1,...)
end
return relay

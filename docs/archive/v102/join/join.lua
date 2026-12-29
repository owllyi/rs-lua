function cases.join(seed)
  local prices,n={},0
  for i=1,256 do prices["SKU"..i]=i+seed end
  for i=1,2048 do n=n+(prices["SKU"..(i%271)] or 0)*(i%6) end
  return n
end

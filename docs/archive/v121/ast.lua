return function(seed)
  local function eval(x)
    if type(x)=="number" then return x end
    return eval(x[1])+eval(x[2])
  end
  local tree=seed
  for i=1,9 do tree={tree,tree} end
  return eval(tree)
end

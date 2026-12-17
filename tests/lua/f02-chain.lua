return function(next)
  return function(x)
    local y = next(x)
    return y + 1
  end
end, function(x) return x end

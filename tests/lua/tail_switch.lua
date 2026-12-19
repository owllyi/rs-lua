-- Alternate closures and rotate four live arguments at each tail call.
local even, odd
function even(n, a, b, c, d)
  if n == 0 then return a, b, c, d end
  return odd(n - 1, b, c, d, a)
end
function odd(n, a, b, c, d)
  if n == 0 then return a, b, c, d end
  return even(n - 1, b, c, d, a)
end
local a, b, c, d = even(500003, 11, 22, 33, 44)
assert(a == 44 and b == 11 and c == 22 and d == 33)
return a * 1000000 + b * 10000 + c * 100 + d

-- Project records through ordinary Lua calls with named and indexed fields.
local function project(row, out, key)
  out.id = row.id
  out[1] = row[key]
  out.hidden = not row.visible
  return out.id + out[1]
end
local rows, out, total = {}, {id=0, hidden=false, 0}, 0
for i=1,256 do rows[i]={id=i, visible=i%3==0, i*7} end
for i=1,500000 do
  local value=project(rows[i%256+1], out, 1)
  if not out.hidden then total=total+value end
end
return total

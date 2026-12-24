local rows={}
for i=1,8192 do
  rows[i]={customer=i%127+1,price=100+i%997,qty=i%8+1,cancelled=i%11==0}
end
local function charge(row)
  local gross=row.price*row.qty
  return gross-(gross>=3000 and gross//10 or 0)
end
local function process(cb)
  local buckets={}
  for i=1,#rows do
    local row=rows[i]
    if not row.cancelled then
      local value=cb and cb(row) or row.price*row.qty
      local id=row.customer
      buckets[id]=(buckets[id] or 0)+value
    end
  end
  local checksum=0
  for id,total in pairs(buckets) do checksum=checksum+id*total end
  return checksum
end
local cb=arg[1]=="callback" and charge
local expected=process(cb)
collectgarbage()
local t=os.clock()
local sum=0
for i=1,60 do sum=sum+process(cb) end
local elapsed=os.clock()-t
assert(sum==60*expected)
print(sum,string.format("%.6f",elapsed))

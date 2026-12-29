local token = {}
local function reader() error(token,0) end
local function read() return load(reader) end
local _,message = read()
print(type(message),message)
assert(type(message)=='string' and message:match('error object is a table value')
       and message:match('stack traceback') and message:match('reader_handler.lua'))
local ok,f,e = pcall(read)
assert(ok and not f and e==token)
local calls = 0
local function handle(err)
  calls = calls+1
  assert(err==token)
  return 'handled'
end
local success,fn,err = xpcall(read,handle)
assert(success and not fn and err=='handled' and calls==1)
assert(assert(load('return 42'))()==42)
print('reader handlers OK')

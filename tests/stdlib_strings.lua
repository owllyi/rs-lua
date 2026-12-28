local s = ("a"):rep(256) .. "X12\0X34"
local a, b, c = s:find("X(%d+)")
assert(a == 257 and b == 259 and c == "12")
assert(s:match("^X%d+") == nil and s:match("^X%d+", 257) == "X12")
assert(s:match("\0X(%d+)") == "34")
for _, q in ipairs{"?", "-", "*"} do
    assert(("ab"):match("X" .. q .. "b") == "b")
end
local nextmatch = s:gmatch("X(%d+)")
assert(nextmatch() == "12" and nextmatch() == "34" and nextmatch() == nil)
assert(("aaa"):match("z[") == nil)
assert(not pcall(string.match, "az", "z["))
assert(string.len(123) == 3)
for _, endian in ipairs{"<", ">"} do
    for width = 1, 16 do
        for _, code in ipairs{"i", "I"} do
            local fmt = endian .. code .. width
            local value = code == "i" and -42 or 214
            local bytes = string.pack(fmt, value)
            local fill = (code == "i" and "\255" or "\0"):rep(width - 1)
            assert(bytes == (endian == "<" and "\214" .. fill or fill .. "\214"))
            local result, pos = string.unpack(fmt, bytes)
            assert(result == value and pos == width + 1)
        end
    end
end

"""Compare full/debug and stripped chunks, plus actual C and Rust results."""
from pathlib import Path
import subprocess
import sys

luac = sys.argv[1]
out = Path("target/text")
out.mkdir(exist_ok=True)
cases = [
    "", "return", "return 1+2*3", "return 2^3^2", "return -2^2", "return 7//-3, 7%-3",
    r'return "a\0b"', r'return "\xAF\255\u{1f680}"', 'return "a\\z\n   x"',
    'return [=[\na\r\nb]=]', "return nil, false, true, nil, nil",
    "return 41,2.5,nil,true,'abc'", "return 1.0", "return -0.0", "return 1/3",
    "return 0xffffffffffffffff, 0x1.8p2, -9223372036854775808",
    "return 65536,65537,-65535,-65536", "return 17 & 5, (7 << 3) | 5",
    "local a=42;return a", "local a=40;local b=2;return a+b",
    "local x=1;return x+2", "local x=1;return 2+x", "local x=10;return x-3",
    "local x=11;return x*3", "local a=42;local b=a;return a,b",
    "local a,b=7,3;return a//b,a%b,a/b,a*b,a^b",
    "local a=1;local a=2;return a", "local a,b;return a,b",
    "\n-- head\nlocal a=40\nlocal b=2\nreturn a+b\n",
    "\n"*150+"return 23", "return 'x','x',1234567,1234567",
    "return '" + "r"*100 + "'", "return "+",".join(map(str, range(150))),
    "local n=100;return (n+2)*3", "return 1/0, -1/0",
]
cases += [
    "local function f() end; f();return f()",
    "local function f() return end;return f()",
    "local function f(x) return x end;return f(42)",
    "local function f(x,y) return x+y end;local z=f(12,30);return z",
    "local function swap(a,b) return b,a end;return swap(1,2)",
    "local function f(a,b) return b,a end;local x,y,z=f(2,3);return x,y,z",
    "local function f(a,b) return b,a end;return (f(2,3))",
    "local function f(a,b) return b,a end;return 0,f(2,3)",
    "local function f(a,b) return b,a end;return f(f(2,3))",
    "local function f(...) return ... end;return f(1,nil,3,nil)",
    "local function f(x,...) return x,... end;return f(1,2,3)",
    "local function f(...) local x,y=...;return y,x end;return f(3,4)",
    "local f=function(x) return x+2 end;return f(40)",
    "return (function(x) return x*2 end)(21)",
    "local x=42;local function f() return x end;return f()",
    "local x=41;local function f(y) return x+y end;return f(1)",
    "local function f(x) return function(y) return x+y end end;return f(2)(40)",
    "local x=42;local function f() return function() return x end end;return f()()",
    "local function outer(x) local function get() return x end;return get end;return outer(42)()",
    "local function f(x,y)\n return x+y\nend\nlocal a=f(20,22)\nreturn a",
    "local function f(a,...) return a,... end;local function g(...) return f(1,...) end;return g(2,3)",
    "return ...",
]
cases += [
    "local a,b=1,2; a,b=b,a; return a,b",
    "local x,y,z=7,8,9; x,y,z=y,z,x; return x,y,z",
    "local a,b=2,3; a=a+b; b=b-1; return a,b",
    "local function f(x) return x,x+1 end;local a,b,c; a,b,c=f(2);return a,b,c",
    "local a,b,c=1,2,3; a,b,c=4; return a,b,c",
    "local x=1;local function inc(y) x=x+y;return x end;return inc(2),inc(3)",
    "local x=0;local function set(v) x=v end;set(42);return x",
    "g=42;return g", "function add(a,b) return a+b end;return add(2,3)",
    "local a=1;function test(x) g=x+a;return g end;return test(41)",
    "local t=_ENV;t.x=42;return t.x", "local t=_ENV;t[1]=7;return t[1]",
    "local t,i=_ENV,1;t[i],i=7,2;return t[1],t[2],i",
    "local x=5;local function f() return x end;local g=f;return g()",
    "local function f(x,...args) return x,args[1],args.n,... end;return f(42,1,nil,3)",
    "local function f(x,...args) args[1]=x;return args.n,... end;return f(7,4,9)",
    "local f;function f(x) return x end; return f(8)",
]
cases += [
    "local t={};return #t", "local t={1,2,3};return #t,t[2]",
    "local t={1;2;3;};return t[1],t[3]",
    "local t={x=3, y=8, [7]=9};return t.x,t.y,t[7]",
    "local t={1,x=2,3,[5]=7,4};return t[1],t[2],t[3],t[5],t.x",
    "local t={a={b=10}};return t.a.b",
    "local i=2;local t={};t[i],i=7,1;return t[1],t[2],i",
    "local i=1;local t={[i]=19,[i+1]=23};return t[i]+t[i+1]",
    "local function f() return 2,3,4 end;local t={1,f()};return #t,t[4]",
    "local function f(...)local t={...};return t[1],t[3] end;return f(1,nil,3)",
    "local t={box={}};t.box.x=42;return t.box.x",
    "local t={}; t[255]=9;t[256]=11;return t[255],t[256]",
    r"return #'abc',#'x\0y'",
]
for n in [49,50,51,100,101,1023,1024,1025,1101]:
    cases.append("local t={"+",".join(map(str,range(1,n+1)))+"};return #t,t[1],t[#t]")
cases += [
    "local t={x=40};function t:add(y) return self.x+y end;return t:add(2)",
    "local t={};function t.set(v) t.x=v end;t.set(42);return t.x",
    "local a={b={}};function a.b:test(x) return x+2 end;return a.b:test(40)",
    "local t={x=5};function t:f(...)return self.x,... end;return t:f(1,2,3)",
    "local function f(x) return x.a end;return f{a=42}",
    "local function f(x) return #x end;return f 'lua'",
    "local t={};function t:f(x) return x[1] end;return t:f{42}",
    "local t={};function t:f(x) return x end;return t:f 'abc'",
    "local t={}; function t:LONGNAME(x) return x end;return t:LONGNAME(42)".replace("LONGNAME","u"*48),
]
cases += [
    "local x=1;do local x=2 end;return x",
    "local f;do local x=42;f=function()return x end end;local x=7;return x,f()",
    "local x=0;for i=1,10 do x=x+i end;return x",
    "local x=0;for i=10,1,-2 do x=x+i end;return x",
    "local x=0;for i=0.25,1.75,0.25 do x=x+i end;return x",
    "local x=0;for i=1,10 do for j=1,3 do x=x+i+j end end;return x",
    "local t={};for i=1,5 do t[i]=function()return i end end;return t[1](),t[4]()",
    "local t={}\nfor i=1,3 do\n local x=i\n t[i]=function()return x+i end\nend\nreturn t[2]()",
    "local x=0;for i=1,0 do end;return x",
]
for name in ["b02-sum","b02-back","b02-nested","p04","p05","p06","p07","p08","p09","p11"]:
    cases.append((Path("tests/lua")/(name+".lua")).read_text())
cases += [
    "local x=1; if x==1 then return 2 else return 3 end",
    "local x=1; if x~=1 then return 2 elseif x==1 then return 3 end;return 4",
    "local x=1;while x<7 do x=x+2 end;return x",
    "local x=15;repeat x=x-1 until x==5;return x",
    "local x=1; repeat local y=x; x=x+1 until y>2; return x",
    "local x=false; if x then return 3 end;return 7",
    "local x=3;return x==2.0,x<3.0,x>=3.0,x=='abc',x==nil,x~=true",
    "local x=1;local a=x>2;return a",
    "local function f(x) if x<=0 then return 0 end;return x+f(x-1) end;return f(1000)",
    "local i=0;local t={};repeat local x=i;t[i]=function()return x end;i=i+1 until i==3;return t[0](),t[2]()",
    (Path("tests/lua/p10.lua")).read_text(),
]
for op in ["==","~=","<",">","<=",">="]:
    for x,y in [("a","b"),("a","7"),("3","b"),("a","20000"),("a+2","b+3")]:
        cases.append(f"local a,b=3,4;return {x}{op}{y}")
cases += [
    "local a,b=1,2;return a and b,a or b,not a,a and b or 3",
    "local a,b=1,2;return a<b and b or a, a>b or a<b,not(a>b)",
    "local a,b=1,2;if a<b and b<7 then return 3 end;return 4",
    "local a,b=1,2;if not a or b>7 then return 3 end;return 4",
    "local x=0;local function f() x=x+1;return 42,17 end;local a=false and f();local b=1 or f();return a,b,x",
    "local x=0;local function f() x=x+1;return 42,17 end;return true and f(),x,false or f()",
    "local x,y,z=false,7,9; return x or y and z, (x or y) and z",
    "local a=1;local b=3;local x=a==1 and b==3;return x",
    "local x=0;while x<5 and x~=2 do x=x+1 end;return x",
]
for x in ("nil","false","true","0","''"):
    for y in ("1","nil","false","true","''"):
        cases.append(f"local x,y={x},{y};return x and y,x or y,x and y or 7, not x")
cases += [
    "local x,y=2,3;return not (x and y), not (x or y)",
    "local a,b,c=1,2,3;return (a<b or b<c) and a or b",
    "local a,b,c=1,2,3;return a<b and b==c, a or b or c",
    "local x=false; x=x or 3;return x",
    "local a=0;if a and not (a>0) then return 1 end;return 2",
]
cases += [
    "local i=0;::again::i=i+1;if i<3 then goto again end;return i",
    "local i=0;goto skip;i=42;::skip:: return i",
    "local x=1;do goto done;local x=7;::done:: end;return x",
    "local x=0;for i=1,10 do if i>3 then break end;x=x+i end;return x",
    "local i=0;while true do if i>8 then break end;i=i+1 end;return i",
    "local i=0;repeat i=i+1;if i==6 then break end until false;return i",
    "local t={};for i=1,10 do t[i]=function() return i end;if i>2 then break end end;return t[2](),t[3]()",
    "local f;do local x=42;f=function()return x end;goto done end;::done::return f()",
    "local i=1;goto a;::b:: i=i+1;goto done;::a:: goto b;::done::return i",
    "local i=0;for k=1,3 do for j=1,4 do i=i+1;break end end;return i",
]
iterator="local function iter(n,i) i=i+1; if i<=n then return i,i*i end end;"
cases += [
    iterator+"local s=0;for i in iter,5,0 do s=s+i end;return s",
    iterator+"local s=0;for i,v in iter,5,0 do s=s+v end;return s",
    iterator+"for k,v,x in iter,2,0 do return k,v,x end",
    iterator+"local s=0;for i,v in iter,10,0 do if i>4 then break end;s=s+v end;return s",
    iterator+"local function all()return iter,3,0 end;local x=0;for k,v in all()do x=x+k+v end;return x",
    iterator+"local t={};for k,v in iter,3,0 do t[k]=function() return k,v end end;return t[1](),t[2]()",
    iterator+"local function f(x) return x end;for i in iter,2,0 do return f(i) end",
    "local function stop()return nil end;for i in stop do return 4 end;return 3",
    (Path("tests/lua/p12.lua")).read_text(),
]
cases.append("local x=1;return x==9223372036854775807,x<9223372036854775807")
cases += [
    "return 'a'..'b'", "local a,b='a','b';return a..b..'c'",
    r"return 'a\0b'..'c'..42 ..'.'",
    "return 'x'.. 2+3 ..'y'", "return 'abc'..3.5", "return 2.0 .. 5 .. -4",
    "local function f(x)return x end;return f('a')..f('b')..f('c')",
    "local x='a';x=x..'z';return x",
    "return 'abc'..('def'..'xyz')",
]
for n in (0,1,39,40,41,512,8192):
    cases.append("return '"+("q"*n)+"'..'x'")
cases += [
    "global <const> *;return abc",
    "global x,y;x=10;y=20;return x+y",
    "local global=42;return global", "global=42;return global",
    "global *;global <const> y; x=41;return x,y",
    "global a;a=21;local function f()return a+a end;return f()",
    "local x=3;do global x;x=11 end;return x,_ENV.x",
    "global x;local x=3;return x",
    "global <const> *;global a; a=123;return a",
]
cases += [
    "global a=42;return a",
    "global a,b=10,20;return a,b",
    "global <const> a,b,c=5;return a,b,c",
    "global a,b,c=1,2,3,4;return a,b,c",
    "local function f()return 1,2,3 end;global a,b=f();return a,b",
    "global function sum(x,y)return x+y end;return sum(19,23)",
    "global function f(n) if n<=0 then return n end;return f(n-1) end;return f(25)",
    "global *;global x=1;global function add(y) return x+y end;return add(41)",
    "local _ENV={};global a=42;return _ENV.a",
    "global abc=3;return abc".replace("abc","z"*60),
]
cases += [
    "local x<const> =42;return x",
    "local <const> x=10;local function f(y) return y+x end;return f(32)",
    "local <const> a,b=21,2;return a*b",
    "local x=42;do local x<const> =7 end;return x",
    "local a<const> =7;local b<const> =a+1;return b",
    "local a<const> =7; do local a=3 end;return a",
    "local x<const> ='abc';local function f() return x end;return f()",
    "local function f() return 42 end;local x<const> =f();return x",
    "local function f() return 42 end;local x<const> =f();local function g()return x end;return g()",
    "local x<close> =nil;return x", "local <close> x=false;return 4",
    "do local x<close> =false end;return 42",
    "local function f()return 42 end;local x<close> =false;return f()",
    "local x,y<close> =1,nil;return x,y",
]
cases += [
    "local t={};local function append(x) t[#t+1]=x end;append(42);return t[1]",
    "local t={40,42}; local i=2;local function get()return t[i] end;return get()",
    "local t={1,2};local function get()return t[#t] end;return get()",
    "local t={1,2};local function key()return 2 end;local function get()return t[key()] end;return get()",
    "local t={1,2};local x=1;local function get()return t[x+1] end;return get()",
    "local x=2; x=-x; return x", "local t={1,2,3}; local x=0; x=#t;return x",
]
cases += [
    'local x=33;return x<<127,x<<-127,x>>128,x>>-127,1<<x,1>>x',
    'local x=33;return x&3.0,3.0|x,x~3.0,1.0<<x,1.0>>x',
    'local function f() return 3 end;return 10-f(),10*f(),10<<f(),10/f()',
    'local x=33;return x==1234567.0,x~=2048.0,x>=256.0,256.0<=x',
    "local x=10;return 42==x, 'x'=='y', 10.0<=x,100+(-x)",
]
cases += [
    'local a,b,c,d=1,2,3,4; d=nil;c=nil;b=nil;a=nil;c=nil;return a,b,c,d',
    'local x; ::L:: local y; if x then return x,y end; x=1;y=2;goto L',
    'local a;repeat local b; if a then return a,b end; a,b=3,4 until false',
    'local x=false;while x or nil do return 0 end;if nil then return 1 end;return 42',
    'local x=1; if x==0 then x=nil end; local z=nil;return x,z',
]
cases += [
    'local t={}\n(function(x) t[x],x=42,20 end)(1);return t[1]',
    'local a={};local function f()a.x,a=42,20 end;local old=a;f();return old.x,a',
    'local a,b={};local function f() b,a.x,a.y,a=a,10,20,30 end;f();return a,b.x,b.y',
    'local a;a=nil\n(function(x)a=x end)(42);return a',
    'local f\nfunction f(x)\n return x+2\nend\nreturn f(40)',
    'local function f(...)\nreturn 1,\n...\nend;return f(2,3)',
]
cases += [
    'local t={1234};return t[1]>1000,t[1]>=2000,#t>256',
    "return 'z'>'a', 'x'..'y'>='xy', 'b'>='c'",
    'local function f()return 1002 end;return f()>1000, f()>=1003',
    'local function f(... _ENV)global a = 10;return a end;return f()',
    'local function f(x)return x end;local x=42;return f(\nx\n)',
    'local function f(x)return x end;return f(\nxxx\n)',
    'return 500000==500001, 1.5==500001, 1.0~=10',
]
large = "local t={x=42};" + "".join(f"t.k{i}={i};" for i in range(147))
cases += [
    large+"t.x=42; t.y=512; return t.x==42,t.y==512,t.k146",
    large+"largeglobal=7; return 8,largeglobal,largeglobal+1,t.x",
    large+"local function m()return 42 end;t.x=m;return t:x()",
]
cases += [
    'return 2^53,2^53,2^60,2^60,2^52,2^52',
    'return 0x1p52,0x1p52,0x1p51,0x1p51,0x1p50,0x1p50,2.5,2.5',
    'local t={x=2^60,y=2^60};return t.x==t.y,t.y==2^60',
    'return 1.7976931348623157e308,1e500,1e500,1.7976931348623157e308',
]
cases += [
    "local function f(a,b,c) end; f(1,2,3); return 42",
    "local x=0; local function f(t,k,v)x=v end;f(nil,nil,42);return x",
    "local function f()local a,b,c=1,2,3 end;f();return 42",
]
cases += [
    "return 999999999999999999,1000000000000000000,9223372036854775807,9223372036854775808",
    "return 1e2, 000123, .5e-1, 0x1p+3, 123456789012345678.0",
    r"""return 'plain', 'plain\x00suffix', "a\z   b", '\x70lain'""",
    "local aa,ab,aba=1,2,3;do local ab=4;aa=ab+aba end;return aa,ab,aba",
    "local t={name=41};t['name']=t.name+1;return 'name',t.name,t['name']",
]
cases += [
    "local t={};(t).x=1;(t)[2]=41;return t.x+t[2]",
    "local t={};local function f()return t end;(f()).x=42;return t.x",
    "return " + "("*196 + "42" + ")"*196,
    "do "*196 + "return 42" + " end"*196,
    "local x;" + ",".join(["x"]*197) + "=42;return x",
    "local f=" + "function() return "*98 + "42" + " end"*98 + ";return 42",
    "global function f() "*80 + "return " + "f{"*115 + "1" + "}"*115 + " end"*80,
]
cases += [
    "x=5;local a=x;do local _ENV={x=10};a=a+x end;return a,x",
    "x=3;local function f() local a=x;do local _ENV={x=9};a=a+x end;return a,x end;return f()",
    "x=2;local a=x;_ENV={x=40};return a+x",
    "x=2;local a=x;do local _ENV={x=5};do local _ENV={x=8};a=a+x end;a=a+x end;return a,x",
    "local x=42;return " + " and ".join(["x"]*1024),
    "local x=false;return " + " or ".join(["x"]*1024 + ["42"]),
    "local x,y=true,false;return x and y or x and y or not x and y, x and (y or x) or y",
]
# A const local can be folded in expressions while still requiring a
# register for a store. Keep a literal _ENV live across the entire RHS.
cases += [
    "local x<const> =1;local t={};t.x=x;return t.x",
    "local x<const> =1;local t={};t[2]=(x);return t[2]",
    "local x<const> =5;local function f() local t={};t.a=x;return t.a+x end;return f()",
    "local x<const> =false;local a=(x or 7);return a,not x,x==false",
    "local _ENV<const> =nil;global x=1",
    "local _ENV<const> =nil;global a,b=4,5",
    "local _ENV<const> =nil;global function f() return 5 end",
    "local _ENV<const> =nil;global " + "k"*90 + "=1",
]
# A parenthesized upvalue is evaluated before the index expression.
# The index may replace that upvalue while the old table is still needed.
cases += [
    "local t={7};local function key() t={42};return 1 end;"
    "local function f() return (t)[key()] end;return f(),t[1]",
    "local t={7};local function key() t={42};return 1 end;"
    "local function f() return t[key()] end;return f(),t[1]",
    "local function f(...args) function args:m()return self[1] end;return args:m() end;return f(42)",
    "local function f(...args) return (args)[1],args[2],(args).n end;return f(6,7)",
]
# Exercise constant interning on either side of the inline scan and the
# bounded index. Include equal suffixes and low integer bits, interior NULs,
# mixed number tags, and a second use after the full-map transition.
for width in (7, 8, 9, 39, 40, 41, 79, 80, 81, 127, 128, 129, 255, 256, 257):
    names = [f"k{i:03}_equal_suffix" for i in range(width)]
    nums = [65537 + 128 * i for i in range(width)]
    init = "".join(f"t.{key}={n};" for key, n in zip(names, nums))
    read = "".join(f"n=n+t.{key}-{v};" for key, v in zip(reversed(names), reversed(nums)))
    cases.append(f"local t={{}};{init}local n=0;{read}return n,t.{names[0]},t.{names[-1]}")
    values = [f"'v{i}\\0_same_suffix'" for i in range(width)]
    values.extend(["65537", "65537.0", "-65537", "-65537.0", "0.0", "-0.0"])
    items = ",".join(values + values[::-1])
    cases.append(f"local t={{{items}}}; return #t,t[1],t[#t],t[{width + 2}]")


bad = ["return 0x", "return 1e+", "return 12abc", r'return "\300"',
       r'return "\xZ0"', "return 'oops", "return (3", "return 1..2"]
bad += [
    "return @", "return 1 ! 2",
    "local x; (x)=1", "local t={};(t.x)=1", "local t={};(t[1])=1",
    "local x; x,(x)=1,2", "local x; (x),x=1,2", "local x; x,2=1,2",
]
failures = []
for no, text in enumerate(cases + bad):
    src = out / f"case{no}.lua"
    src.write_bytes(text.encode())
    is_error = no >= len(cases)
    status = subprocess.run([luac, "-o", out/"ref", src], capture_output=True)
    if status.returncode != int(is_error):
        raise SystemExit(f"unexpected reference status for {text!r}")
    if not is_error:
        subprocess.run([luac, "-s", "-o", out/"ref-s", src], check=True)
    result = subprocess.run(["target/debug/examples/compile", src, out/"rs", out/"rs-s"],
                            capture_output=True)
    if result.returncode != int(is_error) or (is_error and not result.stderr.startswith(b"Error: SyntaxError")):
        failures.append((no, text[:70], result.stderr[:150]))
        continue
    if not is_error:
        for suffix in ["", "-s"]:
            x = (out/("ref"+suffix)).read_bytes()
            y = (out/("rs"+suffix)).read_bytes()
            if x != y:
                i = next((j for j, (a, b) in enumerate(zip(x, y)) if a != b),min(len(x),len(y)))
                failures.append((no, text[:70], "full" if not suffix else "strip",
                                 i, x[i:i+10].hex(), y[i:i+10].hex()))
            else:
                subprocess.run([luac, "-p", out/("rs"+suffix)], check=True)
    if len(sys.argv)>2:
        runs = [subprocess.run([out/f"execute-{tag}", src],capture_output=True,timeout=5)
                for tag in ("c","rs")]
        if any(r.returncode for r in runs) or runs[0].stdout!=runs[1].stdout:
            failures.append((no,text[:70],"runtime",*[r.stdout[:150] for r in runs]))
if failures:
    for case in failures:
        print(case)
    raise SystemExit(f"{len(failures)} differences")
print(f"F01 {len(cases)} programs, {2*len(cases)} exact binary outputs, "
      f"{len(bad)} rejected programs, host results checked={len(sys.argv)>2}")

# Compare acceptance separately from byte-exact diagnostic text.
invalid_jumps = [
    "global x;return y", "global x<const>;x=42", "global <const> *;y=2",
    "global x<close>", "global x;local function f() return y end",
    "local x<const> =1; x=2", "local <const> a=3; local function f() a=2 end",
    "local a <close>, b<close> =nil,nil", "local x<unknown> =1",
    "local a<close> =false; a=false", "for i=1,3 do i=7 end",
    "break", "goto missing", "::again:: ::again::",
    "goto skip;local x=7;::skip::return x",
    "goto hidden;do ::hidden::end",
    "while true do local function f() break end end",
    "do goto target end;local x=1;::target::return x",
]
for text in invalid_jumps:
    src = out / "invalid-jump.lua"
    src.write_text(text)
    for cmd in ([luac, "-p", src], ["target/debug/examples/compile", src, out/"rs", out/"rs-s"]):
        proc = subprocess.run(cmd, capture_output=True, timeout=5)
        if proc.returncode != 1:
            raise SystemExit(f"invalid control transfer {text!r}: {cmd} exited {proc.returncode}")
print(f"F02 {len(invalid_jumps)} invalid jumps or declarations rejected (diagnostics not compared)")

# Require a normal syntax rejection. A panic or a stack-abort must never
# count as a negative test passing just because its exit status is nonzero.
too_deep = [
    "return " + "("*198 + "1" + ")"*198,
    "do "*198 + "return 1" + " end"*198,
    "return " + "{"*198 + "1" + "}"*198,
    "return " + "f("*198 + "1" + ")"*198,
    ",".join(["x"]*199) + "=1",
    "global function f() "*95 + "return " + "f{"*110 + "1" + "}"*110 + " end"*95,
    ("return " + "("*150 + "function() ")*25 + "return 1" + (" end" + ")"*150)*25,
]
for no, text in enumerate(too_deep):
    src = out / "too-deep.lua"
    src.write_text(text)
    ref = subprocess.run([luac, "-p", src], capture_output=True, timeout=5)
    rust = subprocess.run(["target/debug/examples/compile", src, out/"rs", out/"rs-s"],
                          capture_output=True, timeout=5)
    if ref.returncode != 1 or b"C stack overflow" not in ref.stderr:
        raise SystemExit(f"unexpected reference limit at nesting case {no}: {ref.stderr[:150]!r}")
    if (rust.returncode != 1 or not rust.stderr.startswith(b"Error: SyntaxError")
            or b"C stack overflow" not in rust.stderr):
        raise SystemExit(f"nesting case {no} exited {rust.returncode}: {rust.stderr[:150]!r}")
    if len(sys.argv) > 2:
        output = []
        # A protected C load reports this as a runtime error (2).
        for tag in ("c", "rs"):
            run = subprocess.run([out/f"execute-{tag}", src], capture_output=True, timeout=5)
            if (run.returncode or not run.stdout.startswith(b"2 1\n")
                    or b"C stack overflow" not in run.stdout):
                raise SystemExit(f"{tag} host failed nesting case {no}: {run.stdout[:150]!r}")
            output.append(run.stdout)
        if output[0] != output[1]:
            raise SystemExit(f"nesting diagnostics differ for {no}: {output!r}")
print(f"F02 {len(too_deep)} excessive nesting cases rejected without aborting")

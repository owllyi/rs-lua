"""Test official chunks through two builds of the same C host."""
import subprocess
import sys
from pathlib import Path

work = Path("target/vm")
compiler = sys.argv[1]
source = work / "case.lua"
binary = work / "case.luac"
total = 0


def compare(text, argc=0, *, error=None, inspect=None):
    global total
    source.write_text(text)
    subprocess.run([compiler, "-s", "-o", binary, source], check=True)
    outputs = [subprocess.check_output([work / f"execute-{engine}", binary, str(argc), *([inspect[0]] if inspect else [])],
                                       timeout=10) for engine in ("c", "rs")]
    if error:
        ok = all(out.startswith(b"2 1\n") and error in out for out in outputs)
    else:
        ok = outputs[0] == outputs[1] and outputs[0].startswith(b"0 ")
    if inspect:
        ok = ok and all(out.endswith(inspect[1]) for out in outputs)
    if not ok:
        raise SystemExit(f"{text} argc={argc} failed: {[out[:180] for out in outputs]}")
    total += 1


for n in [0, 1, 2, 3, 4, 17, 257, 4096]:
    compare("return ...", n)
    compare("local a,b,c,d=...;return a,b,c,d", n)
    for body in [
        "return x,y,...",
        "return args.n,args[0],args[1],args[2.0],args[3],args[-1],args['1'],...",
        "args[1]=91; return args.n,...",
        "args[2]=nil; args.n=4; return ...",
        "local t=args; local a,b,c=...; return t.n,a,b,c",
        "local function get() return args[1] end; local z=get(); return z,...",
    ]:
        compare(f"local function f(x,y,...args) {body} end; return 0,f(...)", n)

for value in ["nil", "-1", "2.0", "'3'", "1073741824"]:
    compare(f"local function f(...t) t.n={value}; return ... end; return 0,f(1,2,3)",
            error=b"vararg table has no proper 'n'")

# Exercise repeated calls past the numeric loop threshold and its fallbacks.
# Holes count toward t.n, but cannot be silently read as integer zero.
for expr in (
    "t.n", "t[1]", "t[2]", "t.n*x+t[1]", "t[1]-x", "x-t[3]+t.n",
    "t[3]*t[1]-x", "t[1]-t[3]*x+t.n", "t[3]+t[3]+t[3]", "t.n*2+x",
    "t.n-x*x", "t[-1] or 8", "t[4] or 1", "x/t.n", "t[1.0]+t.n", "t.n+0.5*x",
):
    for args in ("i,4,7,11", "i,4,nil,6", "i,0x7fffffffffffffff,nil,-12",
                 "i,3.1,4.0,9", "i,7,2,1,0,nil"):
        compare(f"local function f(x,...t) return {expr} end local sum=0 "
                f"for i=-12,123 do sum=sum+f({args}) end return sum",
                error=b"arithmetic" if expr == "t[2]" and ",nil," in args else None)

for body in (
    "local alias=t; alias[2]=x; return t.n+t[2]",
    "t.n=3; t[3]=8; return t[1]*x+t[3]",
    "t[1]=nil; return t.n+(t[1] or 42)",
    "local a=t; local function g() return a.n end; t[3]=x; return g()+t[3]",
    "t[1]=x; return ...",
    "local z=t[1]; t[1]=t[2]; return z+t.n",
):
    compare(f"local function f(x,...t) {body} end local sum=0 "
            "for i=1,120 do sum=sum+f(i,7,nil,9) end return sum")

for args in ("i,7,nil,2", "i,nil,4"):
    compare("local function f(x,...t) return t[1]+t.n+x end local s=0 "
            f"for i=1,400 do s=s+f({args}) end return s",
            error=b"arithmetic" if args.startswith("i,nil") else None)

print(f"F02 {total} hidden arguments, named varargs, holes, large results and errors OK")

before = total
numbers = ["0", "1", "-1", "0.5", "-0.5", "0/0", "-1/0", "1/0",
           "9007199254740993", "9007199254740992.0", "-9007199254740993",
           "9223372036854775807", "0x1p63", "-0x1p63", "0x8000000000000000"]
for x in numbers:
    for y in numbers:
        compare(f"local x,y={x},{y}; return x==y,x~=y,x<y,x<=y,x>y,x>=y")
    compare(f"local x={x}; return x<1,x<=1,x>1,x>=1,x==1,x==1.0,x==70000")
for x in ("nil", "false", "true", "0", "''"):
    for y in ("nil", "false", "true", "0", "''"):
        compare(f"local x,y={x},{y}; return x and y,x or y,x and y or 17,not x, x==y")
for x, y in [("a", "ab"), ("abc", "abc"), (r"a\0c", r"a\0b"), (r"\255", "Z")]:
    compare(f"local x,y='{x}','{y}'; return x==y,x<y,x<=y,x>y,x>=y")
for text in [
        "local i=0; while i<111 do i=i+1 end; return i",
        "local i=100;repeat i=i-1 until i<=42;return i",
        "local i=0; ::again:: i=i+1; if i<17 then goto again end;return i",
        "local f;do local x=42;f=function()return x end end;local x=7;return x,f()",
        "local n=0;for i=1,100 do if i>35 then break elseif i%2==1 then n=n+i end end;return n"]:
    compare(text)
print(f"F02 {total-before} comparisons, logical operands, branches and closed scopes OK")

before = total
for depth in [0, 1, 199, 200, 201, 1024, 100000]:
    compare(f"""local function sum(n,x)
        if n==0 then return x end
        return sum(n-1,x+n)
    end;return sum({depth},0)""")
    compare(f"""local odd,even
        odd=function(n,...) if n==0 then return 1,... end;return even(n-1,...) end
        even=function(n,...) if n==0 then return 0,... end;return odd(n-1,...) end
        return 7,odd({depth},1,nil,3)""")
    if depth < 100000:
        compare(f"""local function f(n)
            if n==0 then return 0 end
            return 1+f(n-1)
        end;return f({depth})""")
compare("""local function outer(x)
    local function inner()return x end
    return inner()
end; return outer(42)""")
compare("""local function f(x,y,z) return z,y,x end
local function g(x,...) return f(...) end
return g(3,5,7,9)""")
# Both control-flow arms, simultaneous updates, integer wrap, an open
# recursion cell and non-integral arguments that must stay in dispatch.
for cond, start, step in (
    ("n > 0", 137, "n-1"), ("n >= 1", 280, "n-1"), ("n ~= 0", 131, "n-1"),
    ("n < 20", -85, "n+1"), ("n <= -1", -256, "n+1"),
):
    for update in ("x+n", "x-n", "x*n", "n", "19", "x+2"):
        compare(f"local function f(n,x) if {cond} then return f({step},{update}) end "
                f"return n,x end; return f({start},0x7fffffffffffffff)")
for value in ("17", "17.0", "0x7fffffffffffffff", "1.125"):
    compare(f"local function f(n,x,y,z) if n==0 then return x,y,z end "
            f"return f(n-1,y,x+y,x) end local a,b,c=f(143,{value},1,5); return a,b,c")
compare("local function f(i,n,x) if i>=n then return i,x end "
        "return f(i+1,n,x+i) end return f(7,315,15)")
compare("local function f(n) if n==0 then return n end return f(n-1) end return f(512)")
compare("local function f(n,x) if n==0 then return x end return f(n-1,x+n) end "
        "return f(30,{})", error=b"arithmetic")
compare("local function f(n,x) if n==0 then return x end return f(n-1,x+n) end "
        "local g=f; f=function(a,b) return a,b end; return g(25,10)")
print(f"F02 {total-before} recursive, mutual, open and captured tail calls OK")

before = total
for spec in [
        "1,3.7", "3,-1.2,-1", "1.0,3", "0.25,2.25,0.25",
        "3.5,1.9,-0.5", "'2','3.8','0.25'", "1,'2.8'", "1,'-2.7',-1",
        "1,2,-0.5", "3,1,0.25", "1,0/0,1", "0.0,0/0,1.0",
        "9223372036854775805,1/0", "-9223372036854775806,-1/0,-1",
        "0,-1/0,1", "0,1/0,-1", "0,0x8000000000000000,0x8000000000000000"]:
    compare(f"local x,n,v=0,0,nil;for i={spec} do x=x+i; n=n+1;v=i end;return x,n,v")
for spec, message in [
        ("1,3,0", "'for' step is zero"), ("3,3,-0.0", "'for' step is zero"),
        ("nil,1,1", "bad 'for' initial value (number expected, got nil)"),
        ("1,{},1", "bad 'for' limit (number expected, got table)"),
        ("2,3,false", "bad 'for' step (number expected, got boolean)")]:
    compare(f"for i={spec} do end", error=message.encode())
print(f"F02 {total-before} numeric for limits, floats, conversions and errors OK")

for initial in ["0", "false", "''", "{}"]:
    compare(f"answer={initial}; global answer=7", error=b"global 'answer' already defined")
print("F02 declaration checks reject four non-nil initial values")

for key, value in (("a", b"3 1\n"), ("b", b"3 20\n")):
    compare("a=1; global a,b=10,20", error=b"global 'a' already defined", inspect=(key,value))
print("F02 failed global initialization preserves right-to-left assignment order")

# The register prefix must stop before the first operation that can call
# out. Earlier writes to upvalues must happen once, including on fallback.
before = total
for params in ("x", "x,y", "x,y,...args"):
    for argc in (0, 1, 2, 7, 129):
        for body in ("return", "return x", "return y,x,y,x", "h=x; return h",
                     "h=h+1; local t={n=h,x=x}; return t.n,t.x",
                     "h=h+1; local function g() return h,x end; return g()",
                     "h=h+1; if x==17 then return x,h else return y,h end"):
            compare(f"local h=0; local function f({params}) {body} end; "
                    "local a,b,c=f(...); return h,a,b,c,f(...)", argc)

for value in ("-1", "2.0", "3.25", "9007199254740993", "9223372036854775807"):
    for op in ("+", "-", "*", "//"):
        compare("local v=0; local function f(x,y) v=v+1; x=x+1; "
                f"local z=x{op}y; if x<=y then return z,v end; return y,x,z,v end; "
                f"local a,b,c,d=f({value},3); return v,a,b,c,d,f(3,{value})")
for argc in (0, 1, 2, 3, 7, 25, 512):
    for body in ("return t.n,t[1],t[2],t[3],t[t.n]",
                 "local z=t[2]; local a=t.n; return a,z,...",
                 "local a=t; return a.n,a[1],a[3],a[4]"):
        compare(f"local function f(x,...t) {body} end; return 9,f(...)", argc)
print(f"F02 {total-before} register prefixes, upvalues and direct returns OK")

# A short callback-free return can overlap the caller's destination.
# Check discarded, exact, padded and open results with an open upvalue
# below the function. A table constructor forces regular dispatch.
before = total
for actual in (0, 1, 2, 5, 17, 66):
    values = ",".join(str(71+i) for i in range(actual))
    for body in (f"() return {values}", f"() local t={{}}; return {values}",
                 "(...) return ..."):
        prefix = ("local x=91; local function get() return x end; "
                  f"local function f{body} end; ")
        for wanted in (0, 1, 2, 4, 16, 80):
            names = ",".join(f"a{i}" for i in range(wanted))
            assign = f"local {names}=" if wanted else ""
            results = f",{names}" if wanted else ""
            compare(prefix + f"{assign}f(...); return get(){results},x", actual)
        compare(prefix + "return get(),f(...)", actual)
print(f"F02 {total-before} overlapping, padded and open result lists OK")

# B and C may be zero or extend to the final register in a frame.
# TFORCALL uses a shifted function register and a different result count.
before = total
for width in (0, 1, 3, 16, 127, 248):
    args = ",".join(str(i+1) for i in range(width))
    compare(f"local function f(...) return ... end; return -1,f({args})")
    compare(f"local function f(a,b) return b,a end; local x,y=f({args}); return x,y")
for width in (1, 2, 3, 5, 32, 128, 190):
    names = ",".join(f"v{i}" for i in range(width))
    compare("local function iter(stop,k) k=k+1; if k<=stop then return k,21,22 end end; "
            f"local n=0; for {names} in iter,2,0 do n=n+v0+(v{width-1} or 0) end; return n")
# Check the loop backedge, either terminal branch and a return whose
# layout differs from the variables requested by the generic for.
for step, cond, bound, first in (
    ("i+1", "i<=n", 173, 0), ("i+3", "i<n", 310, -3),
    ("i-1", "i>=n", -121, 205), ("i-3", "i>n", -30, 0),
    ("i+1", "i~=n", 0, -201), ("i+1", "i<=n", -5, 0),
):
    for ret in ("i", "i,i*i", "i,i-n", "i,i+n", "i,11", "i,0x7fffffffffffffff"):
        for stmt in (f"if {cond} then return {ret} end",
                     f"if not ({cond}) then return end return {ret}"):
            block = ("for k in f" if ret=="i" else "for k,v in f")
            body = ("s=s+k" if ret=="i" else "s=s+v; x=x-k")
            compare(f"local function f(n,i) i={step}; {stmt} end local s,x=1,0 "
                    f"{block},{bound},{first} do {body} end return s,x")
for init in ("0", "0.5", "0x7fffffffffffffff"):
    compare("local function f(n,i) i=i+1; if i<=n then return i,i*i end end "
            f"local sum={init}; for i,v in f,110,0 do sum=sum+v; if i==37 then break end end "
            "return sum")
compare("local function f(n,i) i=i+1; if i<n then return i,i*i end end "
        "local sum=0 for i,v in f,150,0.5 do sum=sum+v end return sum")
compare("local function f(n,i) i=i+1; if i<=n then return i,i*i end end "
        "local sum=0; for k,v,w in f,25,0 do sum=sum+w end", error=b"arithmetic")
print(f"F02 {total-before} open and wide calls and iterator result lists OK")

# A direct read or update must preserve the key type, including a string
# that looks numeric. Exercise register keys, the immediate forms and
# both constant and register values. A later allocation must not replay
# an earlier update, even if the caller and callee refer to the same table.
before = total
for key in ("1", "2", "3", "1.0", "1.25", "0", "-1", "'1'", "'a'", "false",
            "'missing'", r"'a\0b'", "'" + "q"*60 + "'"):
    for value in ("nil", "17", "false", "'value'"):
        compare("local t={7,8,a=11,['1']=12,[false]=13}; "
                "local function f(t,k,v) local x=t[k]; t[k]=v; return x,t[k] end; "
                f"local x,y=f(t,{key},{value});return x,y,t[{key}],t[1],t.a")
        compare("local t={7,8,a=11,['1']=12,[false]=13}; "
                f"local function f(t) local x=t[{key}]; t[{key}]={value}; "
                f"return x,t[{key}] end; local x,y=f(t);return x,y,t[{key}],t[1],t.a")
for key in ("1", "'a'"):
    for after in ("local x={t}", "t.z=9", "local z=call(t)", "local x=t[3]"):
        compare("local t={8,a=10}; local h=0; local function call(x) return x end; "
                "local function f(t,u,k) h=h+1; t[k]=u[k]+1; "
                f"{after}; return u[k],t[k] end; local a,b=f(t,t,{key}); "
                f"return h,a,b,t[{key}],t.z")
for argc in (0, 1, 2, 4, 7, 512):
    for key in ("1", "2", "3", "'n'", "'1'"):
        compare("local function f(k,...args) local old=args[k]; args[k]=42; "
                f"return old,args[k],args.n,args[1],args[3] end; return 0,f({key},...)", argc)
for key, message in (("nil", b"table index is nil"), ("0/0", b"table index is NaN")):
    compare("local function f(t,k) t.x=t.x+1; t[k]=1 end; "
            f"f({{x=1}},{key})", error=message)
print(f"F02 {total-before} direct table accesses, aliases and checked fallbacks OK")

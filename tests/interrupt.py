"""Interrupt only an isolated child, after it enters the protected function."""
from pathlib import Path
import select
import signal
import subprocess
import sys

traced_loop = "while true do s=s+2 end"

for exe in sys.argv[1:]:
    for loop in ("while true do end", "while true do s=s+1 end", "for i=1,1000000000000 do s=s+i end",
                 "local t={yes=true} for i=1,1000000000000 do if t.yes then s=s+i end end",
                 # Keep the trace trap active while the CLI claims SIGINT.
                 traced_loop,
                 "local function get(t) return t.id end local t={id=7} "
                 "while true do s=(s+get(t))%97 end",
                 "local function get(t) return t[1] end local t={7} "
                 "for i=1,1000000000000 do s=(s+get(t))%97 end",
                 "local f=math.abs for i=1,1000000000000 do s=s+f(i)+1 end",
                 "local f=select for i=1,1000000000000 do f(i,i) end",
                 "local function add(x) s=s+x; return s end local a,b=0,0 "
                 "for i=math.mininteger,math.maxinteger do a=add(i);b=a end",
                 "for i=math.mininteger,math.maxinteger do s=s+i end",
                 "for i=math.maxinteger,math.mininteger,-1 do s=i+s end",
                 "for i=1.0,1e15,1.0 do s=s+i end",
                 "local t={} for i=1,65537 do t[i]=i end "
                 "while true do for i=1,65537 do s=s+t[i] end end",
                 "local t={} for i=1,65537 do t[i]=i end "
                 "while true do for i=65537,2,-1 do s=t[i]+s end end",
                 "local function f(n,x) if n==0 then return x end "
                 "return f(n-1,x+n) end s=f(-1,0)",
                 "local function it(n,i) i=i+1 if i<=n then return i,i*i end end "
                 "for k,v in it,1000000000000,0 do s=s+v end"):
        script = f"""
        local ok,e=pcall(function()
            local s=0
            {"debug.sethook(function() s=s+1 end, '', 1)" if loop == traced_loop else ""}
            print('ready')
            io.stdout:flush()
            {loop}
            return s
        end)
        assert(not ok and tostring(e):find('interrupted!',1,true),tostring(e))
        print(42)
        """
        with subprocess.Popen([Path(exe).resolve(), "-E", "-e", script],
                              stdin=subprocess.DEVNULL, stdout=subprocess.PIPE,
                              stderr=subprocess.PIPE, start_new_session=True,
                              env={"PATH": "/usr/bin:/bin", "LC_ALL": "C"}) as p:
            try:
                if not select.select([p.stdout], [], [], 4)[0] or p.stdout.readline() != b"ready\n":
                    raise RuntimeError("missing readiness marker")
                # Allow the fast loop to start before delivering SIGINT.
                try:
                    p.wait(timeout=0.05)
                    raise RuntimeError("unexpected exit")
                except subprocess.TimeoutExpired:
                    pass
                p.send_signal(signal.SIGINT)
                out, err = p.communicate(timeout=4)
                if (p.returncode, out, err) != (0, b"42\n", b""):
                    raise RuntimeError((exe, loop, p.returncode, out, err))
            finally:
                if p.poll() is None:
                    p.kill()
        print(exe, loop, "OK")

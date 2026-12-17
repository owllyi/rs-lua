/* Exercise the debug library through exactly the same host against Lua 5.5.1
 * and Rust. Only loaded modules in this test are those registered below. */
#include "alloc.h"
#include "lauxlib.h"
#include "lualib.h"
#include <stdio.h>

static int marker;

static void external(lua_State *L, lua_Debug *ar) {
  (void)L; (void)ar;
}

static int native(lua_State *L) {
  lua_pushvalue(L, lua_upvalueindex(1));
  return 1;
}

static int trace(lua_State *L) {
  int n = lua_gettop(L);
  luaL_traceback(L, L, lua_tostring(L, 1), (int)lua_tointeger(L, 2));
  assert(lua_gettop(L) == n + 1);
  return 1;
}

static int fail(lua_State *L) {
  lua_pushlightuserdata(L, &marker);
  return lua_error(L);
}

static int relocate(lua_State *L) {
  assert(lua_checkstack(L, 4000));
  lua_gc(L, LUA_GCCOLLECT);
  return 0;
}

static void show(lua_State *L, int i) {
  switch (lua_type(L, i)) {
    case LUA_TBOOLEAN: fputs(lua_toboolean(L, i) ? "true" : "false", stdout); break;
    case LUA_TNIL: fputs("nil", stdout); break;
    case LUA_TNUMBER:
    case LUA_TSTRING: {
      size_t n;
      const char *s = lua_tolstring(L, i, &n);
      assert(s);
      fwrite(s, 1, n, stdout);
      break;
    }
    case LUA_TLIGHTUSERDATA:
      assert(lua_touserdata(L, i) == &marker);
      fputs("marker", stdout);
      break;
    default: assert(0 && "unexpected result type");
  }
}

static void run(lua_State *L, const char *tag, const char *src, int status) {
  int top = lua_gettop(L);
  assert(luaL_loadbufferx(L, src, strlen(src), "=dbg", "t") == LUA_OK);
  int rc = lua_pcall(L, 0, LUA_MULTRET, 0);
  printf("%s %d", tag, rc);
  for (int i = top + 1; i <= lua_gettop(L); i++) {
    putchar('|');
    show(L, i);
  }
  putchar('\n');
  fflush(stdout);
  assert(rc == status);
  if (rc != LUA_OK) assert(lua_gettop(L) == top + 1);
  lua_settop(L, top);
  lua_gc(L, LUA_GCCOLLECT);
}

#define OK(tag, src) run(L, tag, src, LUA_OK)
#define ERROR(tag, src) run(L, tag, src, LUA_ERRRUN)

/* Called on the child. Inspect and modify its active Lua caller from the
 * main thread without touching any values already on either stack. */
static int inspect(lua_State *T) {
  lua_rawgeti(T, LUA_REGISTRYINDEX, LUA_RIDX_MAINTHREAD);
  lua_State *L = lua_tothread(T, -1);
  lua_pop(T, 1);
  int top = lua_gettop(T);
  int main_top = lua_gettop(L);
  assert(L && L != T);
  luaL_traceback(L, T, "cross", 0);
  printf("foreign|%s\n", lua_tostring(L, -1));
  lua_pop(L, 1);
  OK("active-thread",
     "local d=debug\n"
     "local t=d.getinfo(co,1,'SnlfL')\n"
     "local k,v=d.getlocal(co,1,1)\n"
     "return t.what,t.name,t.currentline,t.func==worker,t.activelines[2],"
     " k,v,d.setlocal(co,1,1,94),d.setlocal(co,1,100,22),d.traceback(co)");
  assert(lua_gettop(T) == top && lua_gettop(L) == main_top);
  return 0;
}

static int pause_here(lua_State *L) {
  return lua_yield(L, lua_gettop(L));
}

static int can_yield(lua_State *L) {
  lua_pushboolean(L, lua_isyieldable(L));
  return 1;
}

static void suspended(lua_State *L) {
  lua_register(L, "pause", pause_here);
  lua_register(L, "can", can_yield);
  lua_State *T = lua_newthread(L);
  lua_setglobal(L, "co");
  OK("attach",
     "log='';local function hook(e,l)\n"
     " log=log..l..(can() and '+' or '-')..';'\n"
     "end;debug.sethook(co,hook,'l')");
  const char *src =
     "local function f(x)\n local a=x+1\n pause(a)\n return a\nend\nreturn true,f(7)";
  assert(luaL_loadbufferx(T, src, strlen(src), "=thread", "t") == LUA_OK);
  int n = 0;
  assert(lua_resume(T, L, 0, &n) == LUA_YIELD && n == 1 && lua_tointeger(T, -1) == 8);
  int top = lua_gettop(T);
  OK("suspended",
     "local d=debug;local i=d.getinfo(co,1,'nSltfL')\n"
     "local a,b=d.getlocal(co,1,2)\n"
     "return i.name,i.what,i.currentline,i.activelines[i.currentline],"
     " a,b,d.setlocal(co,1,2,91),log,d.traceback(co)");
  assert(lua_gettop(T) == top && lua_status(T) == LUA_YIELD);
  lua_pop(T, n);
  lua_gc(L, LUA_GCCOLLECT);
  assert(lua_resume(T, L, 0, &n) == LUA_OK && n == 2 && lua_tointeger(T, -1) == 91);
  OK("resumed", "debug.sethook(co);return log,debug.getinfo(co,0),debug.traceback(co)");

  /* A Lua callback installed by debug.sethook crosses a synchronous C
   * boundary. Native count/line hooks can yield directly (y_hooks.c). */
  T = lua_newthread(L);
  lua_setglobal(L, "co");
  OK("forbid-yield", "debug.sethook(co,function() debug.sethook();pause() end,'l')");
  assert(luaL_loadstring(T, "return 1") == LUA_OK);
  assert(lua_resume(T, L, 0, &n) == LUA_ERRRUN);
  printf("blocked|%s\n", lua_tostring(T, -1));
}

static void exercise(lua_State *L) {
  luaL_openselectedlibs(L, 0, LUA_DBLIBK);
  assert(lua_getglobal(L, LUA_DBLIBNAME) == LUA_TNIL);
  lua_pop(L, 1);
  assert(lua_getfield(L, LUA_REGISTRYINDEX, LUA_PRELOAD_TABLE) == LUA_TTABLE);
  assert(lua_getfield(L, -1, LUA_DBLIBNAME) == LUA_TFUNCTION);
  assert(lua_tocfunction(L, -1) == luaopen_debug);
  lua_pop(L, 2);
  luaL_openselectedlibs(L, LUA_DBLIBK, 0);
  assert(lua_getglobal(L, LUA_DBLIBNAME) == LUA_TTABLE);
  assert(lua_getfield(L, LUA_REGISTRYINDEX, LUA_LOADED_TABLE) == LUA_TTABLE);
  assert(lua_getfield(L, -1, LUA_DBLIBNAME) == LUA_TTABLE && lua_rawequal(L, -1, -3));
  lua_pop(L, 3);
  lua_pushinteger(L, 77);
  lua_pushcclosure(L, native, 1);
  lua_setglobal(L, "native");
  lua_register(L, "fail", fail);
  lua_register(L, "relocate", relocate);
  lua_register(L, "trace", trace);
  lua_register(L, "inspect", inspect);
  assert(lua_pushthread(L));
  lua_setglobal(L, "main");
  lua_State *T = lua_newthread(L);
  lua_setglobal(L, "co");

  lua_newuserdatauv(L, 8, 3);
  lua_setglobal(L, "ud");
  lua_newuserdatauv(L, 0, 0);
  lua_setglobal(L, "empty");
  lua_pushlightuserdata(L, &marker);
  lua_setglobal(L, "light");
  OK("uservalues",
     "local d=debug;local before,exists=d.getuservalue(ud)\n"
     "local value={field='kept'};local ok=d.setuservalue(ud,value)==ud\n"
     "d.setuservalue(ud,function() return 42 end,3);value=nil;relocate()\n"
     "local t,a=d.getuservalue(ud);local f,b=d.getuservalue(ud,3)\n"
     "local bad,flag=d.getuservalue(ud,-2)\n"
     "return before,exists,ok,t.field,a,f(),b,bad,flag,d.getuservalue(4),"
     " d.getuservalue(light),d.getuservalue(empty),d.setuservalue(empty,1),"
     " d.setuservalue(ud,1,4),d.setuservalue(ud,nil,1)==ud,d.getuservalue(ud)");
  ERROR("bad-user", "return debug.setuservalue(light,4)");
  ERROR("missing-user", "return debug.setuservalue(ud)");
  ERROR("bad-slot", "return debug.getuservalue(ud,1.5)");
  OK("metatables",
     "local d=debug; local mt={__metatable=false}; local t={}\n"
     "local a=d.setmetatable(t,mt)==t and d.getmetatable(t)==mt\n"
     "local b=d.setmetatable(3,mt)==3 and d.getmetatable(4.5)==mt\n"
     "d.setmetatable(3,nil);d.setmetatable(t,nil)\n"
     "local r=d.getregistry()\n"
     "return a,b,d.getmetatable(t),d.getmetatable(1),r[3]==main,r[2].co==co");
  OK("getinfo",
     "local function f(x,y,...)\n"
     " local m=debug.getinfo(main,1,'SlnrtufLf')\n"
     " return m.what,m.source,m.short_src,m.linedefined,m.lastlinedefined,"
     " m.currentline,m.nparams,m.nups,m.isvararg,m.namewhat,m.name,"
     " m.ftransfer,m.ntransfer,m.istailcall,m.extraargs,m.func==f,"
     " m.activelines[2],m.activelines[3],m.activelines[4]\n"
     "end;return true,f(2,3,4)");
  OK("function",
     "local function f(a,b) return a+b end\n"
     "local t=debug.getinfo(co,f,'LffnSltur')\n"
     "local c=debug.getinfo(native,'SLuft')\n"
     "return t.what,t.name,t.namewhat,t.currentline,t.nparams,t.isvararg,"
     " t.activelines[1],t.func==f,c.what,c.source,c.nups,c.nparams,c.isvararg,"
     " c.func==native,c.activelines,debug.getinfo(co,0),debug.getinfo(100),"
     " debug.getinfo(1,'').func,debug.getinfo(1,'n').source");
  OK("locals",
     "local d=debug; local function f(a,b,...)\n"
     " local k,x=d.getlocal(main,1,1);local j,y=d.getlocal(1,-1)\n"
     " local key=d.setlocal(1,1,33,99);local va=d.setlocal(main,1,-1,44)\n"
     " return k,x,j,y,key,va,a,b,d.getlocal(1,99),d.setlocal(1,99,1),...\n"
     "end\n"
     "return d.getlocal(f,1),d.getlocal(co,f,2),d.getlocal(f,3),"
     " d.getlocal(native,1),f(11,22,55,66)");
  OK("c-frame",
     "local a=debug.getinfo(0);local k,v=debug.getlocal(0,1)\n"
     "return a.what,a.name,a.namewhat,a.func==debug.getinfo,a.currentline,k,v");
  OK("upvalues",
     "local d=debug; local a,b=11,22\n"
     "local function f() return a end;local function g() return b end\n"
     "local fk,x=d.getupvalue(f,1);local ck,y=d.getupvalue(native,1)\n"
     "local before=d.upvalueid(f,1)==d.upvalueid(g,1)\n"
     "d.upvaluejoin(f,1,g,1);local k=d.setupvalue(f,1,88)\n"
     "local z=d.setupvalue(native,1,99)\n"
     "return fk,x,ck,y,before,d.upvalueid(f,1)==d.upvalueid(g,1),"
     " d.upvalueid(f,0),k,z,f(),g(),a,b,native(),d.getupvalue(f,99)");
  OK("trace",
     "local d=debug;local m={}; local function f()\n"
     " return d.traceback('here'),d.traceback(main,55,0),d.traceback(m)==m,"
     " d.traceback(false,'ignore'),d.traceback(nil,999),d.traceback(co)\n"
     "end;return f()");
  OK("native-trace",
     "local t={};function t:method() return trace('hello',0) end\n"
     "return true,t:method()");
  OK("deep",
     "local function recurse(n)\n"
     " if n==0 then return debug.traceback('deep') end\n"
     " local result=recurse(n-1);return result\n"
     "end;return true,recurse(39)");
  OK("module",
     "local function f() return debug.traceback() end\n"
     "debug.getregistry()._LOADED={sample={some=f}};return f()");
  OK("global",
     "local function f() return debug.traceback() end\n"
     "debug.getregistry()._LOADED={_G={some=f}};return f()");
  OK("prefixed-global",
     "local function f() return debug.traceback() end\n"
     "debug.getregistry()._LOADED={['_G.inner']={some=f}};return f()");
  run(T, "foreign-update",
      "function worker(x)\n inspect()\n return x end\n return true,worker(52)", LUA_OK);
  assert(lua_gettop(T) == 0);

  lua_sethook(L, external, LUA_MASKCALL | LUA_MASKLINE, 31);
  OK("external", "return debug.gethook()");
  lua_sethook(L, NULL, 0, 0);
  OK("hook-thread",
     "local d=debug; local function f() end\n"
     "d.sethook(co,f,'rcl',17);local h,m,n=d.gethook(co)\n"
     "local t=d.getregistry()._HOOKKEY;local a=t[co]==f and d.getmetatable(t)==t\n"
     "d.sethook(co);return h==f,m,n,a,t.__mode,t[co],d.gethook(co),d.gethook()");
  OK("hook-events",
     "local d=debug; local log=''\n"
     "local function hook(event,line)\n"
     " local t=d.getinfo(2,'rnSlt')\n"
     " log=log..event..'/'..(line or '-')..'/'..t.what..'/'..(t.name or '-')"
     " ..'/'..t.ftransfer..'/'..t.ntransfer..'/'..t.currentline..';'\n"
     "end\n"
     "local function f(a,b,...) return a+b,... end\n"
     "local function g(a) return f(a,20,30) end\n"
     "d.sethook(hook,'lrc')\n"
     "local a,b=g(10)\n"
     "local h,m,n=d.gethook(main)\n"
     "d.sethook(nil)\n"
     "return a,b,h==hook,m,n,log");
  OK("hook-slots",
     "local log='';local d=debug;local function hook()\n"
     " local i=d.getinfo(2,'nr');log=log..(i.name or '?')..'/'..i.ftransfer..'/'..i.ntransfer..';'\n"
     "end;local function f(v) return hook(v) end\n"
     "d.sethook(hook,'r');d.getinfo(1);d.getinfo(f,'nfL');d.getinfo(co,f,'L')\n"
     "d.getmetatable(3);d.setmetatable({},{});d.getregistry()\n"
     "d.getlocal(f,1);d.getlocal(1,1);d.setlocal(1,100,0);d.getupvalue(f,1)\n"
     "d.setupvalue(f,1,hook);d.upvalueid(f,1);d.gethook();d.traceback()\n"
     "d.sethook();return log");
  OK("hook-count",
     "local n=0;local function hook(e)\n"
     " n=n+1; if n==2 then relocate() end; if n==5 then debug.sethook() end\n"
     "end;debug.sethook(hook,'',1)\n"
     "local total=0; for i=1,20 do total=total+i end\n"
     "return total,n,debug.gethook()");
  ERROR("hook-error",
        "debug.sethook(function() debug.sethook();fail() end,'l')\n"
        "return 1");
  assert(lua_gethook(L) == NULL);
  OK("recovery", "return 7,debug.gethook()");

  ERROR("bad-option", "return debug.getinfo(1,'X')");
  ERROR("bad-prefix", "return debug.getinfo(native,'>S')");
  ERROR("bad-level", "return debug.getlocal(co,5,1)");
  ERROR("bad-type", "return debug.getinfo(debug.setmetatable({},{__name='Node'}))");
  ERROR("bad-self", "return debug:getinfo(1)");
  ERROR("bad-fraction", "return debug.getlocal(1,1.5)");
  ERROR("bad-index", "return debug.upvaluejoin(native,2,native,1)");
  ERROR("bad-closure", "return debug.upvaluejoin(native,1,native,1)");
  ERROR("bad-hook", "return debug.sethook(33,'r')");
  ERROR("missing", "return debug.setlocal(1,1)");
  ERROR("bad-meta", "return debug.setmetatable(1,false)");
  suspended(L);
}

static int hold(lua_State *L) {
  lua_toclose(L, 1);
  lua_pushinteger(L, 43);
  return 1;
}

/* A resumed native activation returns only after its continuation finishes.
 * A protected error has already discarded its failed frame during __close. */
static void resumed_frames(void) {
  lua_State *L = luaL_newstate();
  assert(L);
  luaL_openselectedlibs(L, LUA_GLIBK | LUA_COLIBK | LUA_DBLIBK, 0);
  lua_setwarnf(L, NULL, NULL);  /* the test finalizer deliberately errors */
  OK("finalizer-name",
     "local d=debug;local seen\n"
     "local function inner()\n"
     " local i,j=d.getinfo(1,'n'),d.getinfo(2,'n')\n"
     " seen=i.name..'/'..i.namewhat..'/'..j.name..'/'..j.namewhat\n"
     "end\n"
     "setmetatable({},{__gc=function()inner();error('gc')end})\n"
     "collectgarbage();assert(seen=='inner/upvalue/__gc/metamethod')\n"
     "local function after() return d.getinfo(1,'n').name end\n"
     "return seen,after()");
  OK("resume-hook",
     "local c,d=coroutine,debug;local trace=''\n"
     "local t=c.create(function()\n"
     " return pcall(function()\n"
     "  return c.yield(10)\n"
     " end)\n"
     "end)\n"
     "d.sethook(t,function(e)\n"
     " local i=d.getinfo(2,'nr')\n"
     " trace=trace..e..'/'..(i.name or '-')..'/'..i.ftransfer..'/'..i.ntransfer..';'\n"
     "end,'clr')\n"
     "local ok,v=c.resume(t);assert(ok and v==10)\n"
     "local a,b,x,y=c.resume(t,21,22);assert(a and b and x==21 and y==22)\n"
     "return trace");
  lua_register(L, "hold", hold);
  OK("native-close-hook",
     "local c,d=coroutine,debug;local log=''\n"
     "for _,mode in ipairs{'plain','suspend','error','hookerror'} do\n"
     " local n=0;local t=c.create(function()\n"
     "  return hold(setmetatable({},{__close=function()\n"
     "   n=n+1;if mode=='suspend' then c.yield(17) elseif mode=='error' then error(19) end\n"
     "   n=n+1\n"
     "  end}))\n"
     " end)\n"
     " d.sethook(t,function() local i=d.getinfo(2,'fr')\n"
     "  if i.func==hold then\n"
     "   assert(n==2 and i.ftransfer==2 and i.ntransfer==1);log=log..mode..';'\n"
     "   if mode=='hookerror' then error(29) end\n"
     "  end\n"
     " end,'r')\n"
     " local ok,v=c.resume(t)\n"
     " if mode=='suspend' then assert(ok and v==17);ok,v=c.resume(t) end\n"
     " if mode=='error' then assert(not ok and v==19)\n"
     " elseif mode=='hookerror' then assert(not ok and v==29)\n"
     " else assert(ok and v==43) end\n"
     " c.close(t)\n"
     "end;return log");
  OK("base-transfer",
     "local d,t,log=debug,{},''\n"
     "d.sethook(function() local i=d.getinfo(2,'nrS')\n"
     " if i.what=='C' then log=log..(i.name or '-')..'/'..i.ftransfer..'/'..i.ntransfer..';' end\n"
     "end,'r')\n"
     "setmetatable(t,{},0);rawset(t,'k',1,0);rawget(t,'k',0);next(t);next(t,'k')\n"
     "pcall(error,7);xpcall(error,function()return 8 end,7);d.sethook()\n"
     "return log");
  OK("close-retry",
     "local c,d=coroutine,debug; local n,lines=0,''\n"
     "local function item() return setmetatable({},{__close=function()c.yield(9)end}) end\n"
     "local t=c.create(function()\n"
     " local a <close> = item()\n"
     " do local b <close> = item() end\n"
     " local x <close> = item()\n"
     " return 11\n"
     "end)\n"
     "d.sethook(t,function(e,l) if e=='count' then n=n+1 else lines=lines..l..',' end end,'l',1)\n"
     "for i=1,4 do local ok,v=c.resume(t); assert(ok and v==(i==4 and 11 or 9)) end\n"
     "return n,lines");
  OK("unwind-frame",
     "local c,d=coroutine,debug\n"
     "local function f()\n"
     " local x <close> = setmetatable({},{__close=function(_,err)\n"
     "  local i=d.getinfo(2,'nS');assert(err==43 and i.what=='C' and i.name=='pcall')\n"
     "  if c.isyieldable() then c.yield(17);assert(d.getinfo(2,'n').name=='pcall') end\n"
     " end});error(43)\n"
     "end\n"
     "local t=c.create(function() return pcall(f) end)\n"
     "local ok,v=c.resume(t);assert(ok and v==17)\n"
     "local a,b,e=c.resume(t);assert(a and not b and e==43)\n"
     "return pcall(f)");
  lua_close(L);
}

static int huge_trace(lua_State *L) {
  char msg[2048];
  memset(msg, 'z', sizeof(msg)-1);
  msg[sizeof(msg)-1] = '\0';
  luaL_traceback(L, L, msg, 0);
  return 1;
}

int main(void) {
  Ledger a = {0};
  lua_State *L = lua_newstate(tracked_alloc, &a, 47);
  assert(L);
  resumed_frames();
  exercise(L);
  assert(lua_gettop(L) == 0);
  lua_pushcfunction(L, huge_trace);
  a.fail_at = a.allocations + 1;
  int rc = lua_pcall(L, 0, 1, 0);
  a.fail_at = 0;
  assert(rc == LUA_ERRMEM && lua_gettop(L) == 1);
  lua_pop(L, 1);
  lua_pushcfunction(L, huge_trace);
  assert(lua_pcall(L, 0, 1, 0) == LUA_OK && lua_rawlen(L, -1) > 2048);
  lua_close(L);
  assert(!a.bytes && !a.live);
  puts("debuglib: allocation failure, recovery, teardown OK");
  return 0;
}

/* Same public SDK host is linked separately to Lua and the Rust runtime.
 * Its complete event stream is compared by make hooks. */
#include "alloc.h"
#include "lauxlib.h"
#include <limits.h>
#include <stdio.h>

enum { ALL = LUA_MASKCALL | LUA_MASKRET | LUA_MASKLINE | LUA_MASKCOUNT };
static int events[5], inside, reentered, token;
static Ledger ledger;

static const char *known(const char *name) {
  return name ? name : "-";
}

static void load(lua_State *L, const char *src, const char *name) {
  int rc = luaL_loadbufferx(L, src, strlen(src), name, "t");
  if (rc) fprintf(stderr, "load %s: %s\n", name, lua_tostring(L,-1));
  assert(rc == LUA_OK);
}

static void run(lua_State *L, const char *src, int want) {
  lua_settop(L, 0);
  lua_gc(L, LUA_GCCOLLECT);
  load(L, src, "=events");
  int rc = lua_pcall(L, 0, LUA_MULTRET, 0);
  if (rc) fprintf(stderr, "run %s: %s\n", src, lua_tostring(L,-1));
  assert(rc == LUA_OK && lua_gettop(L) == 1 && lua_tointeger(L,1) == want);
  lua_Debug ar;
  assert(!lua_getstack(L,0,&ar));
  assert(!lua_getstack(L,-1,&ar));
  assert(!lua_getstack(L,INT_MAX,&ar));
}

static void describe(lua_State *L, lua_Debug *ar) {
  int top = lua_gettop(L);
  assert(lua_getinfo(L, "nSlutrf", ar));
  assert(lua_gettop(L) == top+1 && lua_isfunction(L,-1));
  lua_pop(L,1);
  assert(ar->srclen == strlen(ar->source));
  printf("%s@%s %s/%s %d-%d:%d u%d p%d v%d t%d+%d r%d,%d",
      ar->what, ar->short_src, ar->namewhat, known(ar->name),
      ar->linedefined, ar->lastlinedefined, ar->currentline,
      ar->nups, ar->nparams, ar->isvararg, ar->istailcall,
      ar->extraargs, ar->ftransfer, ar->ntransfer);
}

/* Activity during a hook must not recursively fire the hook. Both
 * reallocatable stacks move before reusing the original lua_Debug. */
static void nested(lua_State *L, lua_Debug *ar) {
  int top = lua_gettop(L), line = ar->currentline;
  assert(lua_checkstack(L, 5000));
  load(L, "local function f(n) if n==0 then return 1 end "
          "return 1+f(n-1) end return f(48)", "=nested");
  assert(lua_pcall(L,0,1,0) == LUA_OK && lua_tointeger(L,-1) == 49);
  lua_pop(L,1);
  assert(lua_gettop(L) == top);
  lua_gc(L, LUA_GCCOLLECT);
  assert(lua_getinfo(L,"lr",ar) && ar->currentline == line);
  reentered++;
}

static void record(lua_State *L, lua_Debug *ar) {
  assert(!inside && ar->event >= 0 && ar->event < 5);
  inside = 1;
  events[ar->event]++;
  lua_Debug frame;
  assert(lua_getstack(L,0,&frame));
  assert(lua_getinfo(L,"l",&frame));
  printf("%d:%d top%d ", ar->event, ar->currentline, lua_gettop(L));
  describe(L, ar);
  assert(ar->currentline == frame.currentline);
  if (lua_getstack(L,1,&frame)) {
    assert(lua_getinfo(L,"Sltr",&frame));
    printf(" <- %s:%d:%d", frame.what, frame.currentline, frame.istailcall);
    assert(!frame.ftransfer && !frame.ntransfer);
  }
  putchar('\n');
  if (!reentered && ar->event == LUA_HOOKLINE) nested(L,ar);
  /* Omit a pop deliberately: hook dispatch must recover the original top. */
  lua_pushinteger(L, 9001);
  inside = 0;
}

static int add(lua_State *L) {
  lua_pushinteger(L,lua_tointeger(L,-1) + lua_tointeger(L,-2));
  return 1;
}

static int setmt(lua_State *L) {
  lua_setmetatable(L,1);
  return 1;
}

static void trace_calls(lua_State *L) {
  lua_sethook(L,record,0,29);
  assert(!lua_gethook(L) && !lua_gethookmask(L) && lua_gethookcount(L)==29);
  lua_sethook(L,record,ALL,1);
  assert(lua_gethook(L)==record && lua_gethookmask(L)==ALL && lua_gethookcount(L)==1);
  run(L, "local function plus(a,b)\n return a+b\nend\n"
         "local function tail(x,...)\n return plus(x,...)\nend\n"
         "local z=tail(9,11)\nlocal a,b=8,14\nreturn add(z,plus(a,b))", 42);
  run(L, "local function iter(s,i)\n if i<s then return i+1 end\nend\n"
         "local sum=0\nfor i in iter,3,0 do\n sum=sum+i\nend\nreturn sum",6);
  run(L, "local t={f=add}\nfunction t:m(n) return self.f(n,2) end\n"
         "local a=t:m(5)\nlocal b=t.f(1,2)\nreturn a+b",10);
  run(L, "local t=setmt({}, {__call=add})\n"
         "local u=setmt({}, {__call=t})\nlocal x=u(1,2)\nreturn t(x,39)",42);
  run(L, "local t=setmt({}, {__call=function(self,x) return x+1 end,"
         "__add=function(a,b) return b+1 end})\n"
         "local x=t(4)\nreturn t+x",6);
  run(L, "local function f(a,...v)\n v[1]=a+v[1]\n return v[1]\nend\n"
         "local x=f(19,23,nil,5,7,11)\nreturn x",42);
  run(L, "local function f() end\nlocal function g(a) return a end\n"
         "f()\nlocal y=g(42,2,3,4,5)\nreturn y",42);
  assert(reentered==1);
  for (int i=0; i<5; ++i) assert(events[i]>0);
  lua_sethook(L,record,LUA_MASKLINE|LUA_MASKCOUNT,7);
  run(L, "local x=0\nfor i=1,40 do x=x+i end\nreturn x",820);
  lua_sethook(L,NULL,ALL,5);
  assert(!lua_gethook(L) && !lua_gethookmask(L) && lua_gethookcount(L)==5);
}

static int inspect(lua_State *L) {
  lua_Debug ar;
  assert(lua_getstack(L,0,&ar));
  describe(L,&ar); putchar('\n');
  assert(!lua_getinfo(L,"?", &ar));
  assert(!strcmp(lua_getlocal(L,&ar,1),"(C temporary)"));
  assert(lua_tointeger(L,-1)==4);
  lua_pop(L,1);
  assert(lua_getstack(L,1,&ar));
  describe(L,&ar); putchar('\n');
  assert(lua_checkstack(L,25000));
  lua_gc(L,LUA_GCCOLLECT);
  assert(!strcmp(lua_getlocal(L,&ar,1),"x") && lua_tointeger(L,-1)==4);
  lua_pop(L,1);
  assert(!strcmp(lua_getlocal(L,&ar,-1),"(vararg)") && lua_tointeger(L,-1)==7);
  lua_pop(L,1);
  assert(!lua_getlocal(L,&ar,0) && !lua_getlocal(L,&ar,-2));
  assert(!lua_getlocal(L,&ar,INT_MIN) && !lua_getlocal(L,&ar,INT_MAX));
  lua_pushinteger(L,13);
  int top=lua_gettop(L);
  assert(!lua_setlocal(L,&ar,500) && lua_gettop(L)==top);
  assert(!strcmp(lua_setlocal(L,&ar,1),"x") && lua_gettop(L)==top-1);
  lua_pushinteger(L,29);
  assert(!strcmp(lua_setlocal(L,&ar,-1),"(vararg)"));
  assert(lua_getstack(L,2,&ar) && !lua_getstack(L,3,&ar));
  describe(L,&ar); putchar('\n');
  return 0;
}

static void change(lua_State *L, lua_Debug *ar) {
  assert(lua_getinfo(L, "nSurt", ar));
  if (ar->what[0]=='m') return;
  assert(ar->ntransfer > 0);
  int n=ar->ftransfer;
  const char *name=lua_getlocal(L,ar,n);
  assert(name && lua_isinteger(L,-1));
  printf("transfer %d %s %s %d %lld\n",ar->event,ar->what,name,n,
         (long long)lua_tointeger(L,-1));
  lua_pushinteger(L,lua_tointeger(L,-1)+1);
  assert(lua_setlocal(L,ar,n));
  lua_pop(L,1);
}

/* A suspended caller can overwrite its temporary containing the original
 * function. An active variadic callee uses its own, virtual function slot. */
static int clear_temporary(lua_State *L) {
  lua_Debug ar;
  assert(lua_getstack(L,2,&ar));
  assert(!strcmp(lua_getlocal(L,&ar,2),"(temporary)") && lua_isfunction(L,-1));
  lua_pop(L,1);
  lua_pushnil(L);
  assert(lua_setlocal(L,&ar,2));
  assert(!strcmp(lua_getlocal(L,&ar,3),"(temporary)") && lua_isnil(L,-1));
  lua_pop(L,1);
  lua_gc(L,LUA_GCCOLLECT);
  return 0;
}

static void locals(lua_State *L) {
  lua_register(L,"clear_temporary",clear_temporary);
  run(L,"local function f(x,...) clear_temporary() local function cap() return x end "
        "local r=cap() return r end local r=f(42) return r",42);
  run(L,"local function f(x,...) clear_temporary() local function cap() return x end "
        "local r=cap() return r end local r=f(42,17) return r",42);
  run(L,"local function f(x,...)\n inspect(x)\n return x+(...)\nend\n"
        "local result=f(4,7)\nreturn result",42);
  lua_sethook(L,change,LUA_MASKCALL|LUA_MASKRET,0);
  run(L,"local function f(a,b)\n return add(a,b)\nend\nlocal x=f(8,30)\nreturn x",42);
  lua_sethook(L,NULL,0,0);
}

static void inactive(lua_State *L) {
  lua_settop(L,0);
  load(L,"return function(a,b,...)\n local k=a+b\n return k,...\nend","@hello.lua");
  assert(lua_pcall(L,0,1,0)==LUA_OK);
  assert(!strcmp(lua_getlocal(L,NULL,1),"a") && !strcmp(lua_getlocal(L,NULL,2),"b"));
  assert(!lua_getlocal(L,NULL,3) && !lua_getlocal(L,NULL,-1));
  lua_Debug ar;
  lua_pushvalue(L,1);
  assert(lua_getinfo(L,">nSlutrLf",&ar) && lua_gettop(L)==3);
  assert(lua_rawequal(L,1,2) && lua_istable(L,3));
  assert(!ar.name && !*ar.namewhat && !strcmp(ar.short_src,"hello.lua"));
  assert(ar.nparams==2 && ar.isvararg && ar.currentline==-1 && !ar.istailcall);
  printf("L");
  for(int i=0;i<6;++i) {
    lua_rawgeti(L,3,i);
    if(lua_toboolean(L,-1)) printf(" %d",i);
    lua_pop(L,1);
  }
  putchar('\n');
  lua_settop(L,0);
  lua_pushinteger(L,1); lua_pushcclosure(L,add,1);
  assert(!lua_getlocal(L,NULL,1) && lua_getinfo(L,">SulfL",&ar));
  assert(ar.nups==1 && ar.nparams==0 && ar.isvararg && ar.currentline==-1);
  assert(!strcmp(ar.short_src,"[C]") && lua_isnil(L,2));
  const char *names[] = {"=literal", "@long/directory/abcdefghijklmnopqrstuvwxyz/abcdefghijklmnopqrstuvwxyz/long.lua",
    "a multiline chunk\nsecond line", "a very long string with more than sixty characters on one source line"};
  for(size_t i=0;i<sizeof(names)/sizeof(*names);++i) {
    lua_settop(L,0);
    load(L,"return 1",names[i]);
    assert(lua_getinfo(L,">S",&ar) && lua_gettop(L)==0);
    assert(ar.srclen==strlen(names[i]) && !strcmp(ar.source,names[i]));
    printf("source %zu %s\n",ar.srclen,ar.short_src);
  }
}

static int reject_event, rejected;
static void reject(lua_State *L, lua_Debug *ar) {
  if (ar->event==reject_event) {
    rejected++;
    lua_pushlightuserdata(L,&token);
    lua_error(L);
  }
}

static void errors(lua_State *L) {
  for (int event=0;event<5;++event) {
    for (int attempt=1;attempt<=2;++attempt) {
      lua_settop(L,0);
      load(L,"local function f() return 42 end\nreturn f()","=error");
      reject_event=event;
      lua_sethook(L,reject,ALL,1);
      assert(lua_pcall(L,0,1,0)==LUA_ERRRUN);
      assert(lua_gettop(L)==1 && lua_touserdata(L,-1)==&token);
      lua_Debug ar;
      assert(!lua_getstack(L,0,&ar));
      assert(rejected==event*2+attempt);
    }
  }
  lua_sethook(L,NULL,0,0);
  run(L,"return 42",42);
}


static int switched, activated;
static void once(lua_State *L, lua_Debug *ar) {
  assert(ar->event==LUA_HOOKLINE && ar->currentline==2);
  assert(lua_gethook(L)==once && lua_gethookmask(L)==LUA_MASKLINE);
  assert(lua_getinfo(L,"l",ar) && ar->currentline==2);
  lua_sethook(L,NULL,0,0);
  switched++;
}

static void switch_hook(lua_State *L, lua_Debug *ar) {
  assert(ar->event==LUA_HOOKCALL && !switched);
  lua_sethook(L,once,LUA_MASKLINE,0);
}

static int activate(lua_State *L) {
  activated++;
  lua_sethook(L,record,ALL,3);
  return 0;
}

static void dynamic(lua_State *L) {
  lua_sethook(L,switch_hook,LUA_MASKCALL,0);
  run(L,"\nlocal x=40\nreturn x+2",42);
  assert(switched==1 && !lua_gethook(L));
  lua_register(L,"activate",activate);
  run(L,"local x=40\nactivate()\nlocal y=2\nreturn x+y",42);
  assert(activated==1);
  lua_sethook(L,record,LUA_MASKCOUNT,1);
  run(L,"local function f(x,...) return ... end\n"
        "local t={f(1,10,11,12,9)}\nreturn t[1]+t[2]+t[3]+t[4]",42);
  lua_sethook(L,record,LUA_MASKLINE,0);
  char src[512]="local x=2";
  size_t start=strlen(src);
  memset(src+start,'\n',224);
  strcpy(src+start+224,"return x+40");
  run(L,src,42);
  lua_sethook(L,NULL,0,0);
  load(L,src,"=abs");
  lua_Debug ar;
  assert(lua_getinfo(L,">L",&ar));
  lua_rawgeti(L,-1,225);
  assert(lua_toboolean(L,-1));
  lua_settop(L,0);
}

static unsigned char binary[4096];
static int save_block(lua_State *L, const void *p, size_t n, void *ud) {
  (void)L;
  size_t *used=ud;
  assert(n<=sizeof(binary)-*used);
  if(n) memcpy(binary+*used,p,n);
  *used+=n;
  return 0;
}

static void stripped(lua_State *L) {
  lua_settop(L,0);
  load(L,"local x=21\nlocal function f(y) return x+y end\nreturn f(21)","=stripped");
  size_t n=0;
  assert(!lua_dump(L,save_block,&n,1));
  lua_pop(L,1);
  assert(luaL_loadbufferx(L,(const char *)binary,n,"=loaded","b")==LUA_OK);
  lua_Debug ar;
  lua_pushvalue(L,1);
  assert(lua_getinfo(L,">SL",&ar));
  assert(!strcmp(ar.source,"=?") && !strcmp(ar.short_src,"?"));
  for(int i=0;i<6;++i) {
    assert(lua_rawgeti(L,2,i)==LUA_TNIL);
    lua_pop(L,1);
  }
  lua_pop(L,1);
  int before=events[LUA_HOOKLINE];
  lua_sethook(L,record,ALL,1);
  assert(lua_pcall(L,0,1,0)==LUA_OK && lua_tointeger(L,-1)==42);
  assert(events[LUA_HOOKLINE]==before+2);
  lua_sethook(L,NULL,0,0);
}

static int nested_error(lua_State *L) {
  lua_Debug current, parent;
  assert(lua_getstack(L,0,&current) && lua_getstack(L,1,&parent));
  assert(lua_getinfo(L,"nr",&current) && !strcmp(current.namewhat,"hook"));
  assert(lua_getinfo(L,"r",&parent) && parent.ftransfer==1);
  lua_pushlightuserdata(L,&token);
  return lua_error(L);
}

static void throw_nested(lua_State *L, lua_Debug *ar) {
  assert(ar->event==LUA_HOOKCALL);
  lua_pushcfunction(L,nested_error);
  lua_call(L,0,0);
  abort();
}

static void fail_lines(lua_State *L, lua_Debug *ar) {
  ledger.fail_at=ledger.allocations+1;
  lua_getinfo(L,"L",ar);
  abort();
}

static void protected_hooks(lua_State *L) {
  lua_settop(L,0);
  load(L,"return 1","=throw");
  lua_sethook(L,throw_nested,LUA_MASKCALL,0);
  assert(lua_pcall(L,0,1,0)==LUA_ERRRUN && lua_touserdata(L,-1)==&token);
  lua_settop(L,0);
  lua_pushcfunction(L,add);
  lua_pushinteger(L,20);
  lua_pushinteger(L,22);
  reject_event=LUA_HOOKRET;
  lua_sethook(L,reject,LUA_MASKRET,0);
  assert(lua_pcall(L,2,1,0)==LUA_ERRRUN && lua_touserdata(L,-1)==&token);
  lua_settop(L,0);
  load(L,"return 2","=memory");
  lua_sethook(L,fail_lines,LUA_MASKLINE,0);
  int code=lua_pcall(L,0,1,0);
  ledger.fail_at=0;
  assert(code==LUA_ERRMEM && lua_gettop(L)==1);
  lua_sethook(L,record,LUA_MASKRET,0);
  run(L,"return 42",42);
  lua_sethook(L,NULL,0,0);
}

int main(void) {
  lua_State *L=lua_newstate(tracked_alloc,&ledger,81);
  assert(L && !lua_gethook(L) && !lua_gethookmask(L) && !lua_gethookcount(L));
  lua_register(L,"add",add);
  lua_register(L,"inspect",inspect);
  lua_register(L,"setmt",setmt);
  trace_calls(L);
  locals(L);
  inactive(L);
  errors(L);
  dynamic(L);
  stripped(L);
  protected_hooks(L);
  lua_close(L);
  assert(!ledger.live && !ledger.bytes);
  puts("hooks: events, stack growth, frame info, locals and error recovery OK");
}

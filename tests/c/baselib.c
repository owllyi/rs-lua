#include "alloc.h"
#include "lauxlib.h"
#include "lualib.h"
#include <stdio.h>

static int checks, errors, dump, values;

static int execute(lua_State *L, const char *code) {
  assert(lua_gettop(L)==0);
  int rc=luaL_loadbufferx(L,code,strlen(code),"=base-probe","t");
  if (rc) fprintf(stderr,"load %s: %s\n",code,lua_tostring(L,-1));
  assert(rc==LUA_OK);
  return lua_pcall(L,0,LUA_MULTRET,0);
}

static void run(lua_State *L, const char *code, const char *reason) {
  int rc=execute(L,code);
  if (reason) {
    if (rc!=LUA_ERRRUN || !lua_isstring(L,-1) || !strstr(lua_tostring(L,-1),reason))
      fprintf(stderr,"%s: expected %s, got %s\n",code,reason,
              rc && lua_isstring(L,-1) ? lua_tostring(L,-1) : "other result");
    assert(rc==LUA_ERRRUN && lua_gettop(L)==1 && lua_isstring(L,-1));
    assert(strstr(lua_tostring(L,-1),reason));
    ++errors;
  } else {
    if (rc || lua_gettop(L)!=1 || !lua_isboolean(L,1) || !lua_toboolean(L,1))
      fprintf(stderr,"%s: %s\n",code,rc && lua_isstring(L,-1) ? lua_tostring(L,-1) : "false");
    assert(rc==LUA_OK && lua_gettop(L)==1 && lua_isboolean(L,1) && lua_toboolean(L,1));
    ++checks;
  }
  lua_settop(L,0);
  lua_gc(L,LUA_GCCOLLECT);
}

#define CHECK(code) run(L,code,NULL)
#define BAD(code,err) run(L,code,err)

static void conversions(lua_State *L) {
  CHECK("return _G._G==_G and _VERSION=='Lua 5.5' and _G.ipairsaux==nil");
  CHECK("return type(nil)=='nil' and type(false)=='boolean' and type(1)=='number' "
        "and type(1.5)=='number' and type('x')=='string' and type({})=='table' "
        "and type(type)=='function' and type(function() end)=='function'");
  CHECK("return tostring(nil)=='nil' and tostring(false)=='false' and "
        "tostring(true)=='true' and tostring(-42)=='-42' and tostring(1.0)=='1.0' "
        "and tostring('a\\0b')=='a\\0b' and tostring(-0.0)=='-0.0'");
  CHECK("local t={} return type(tostring(t))=='string' and tostring(t)==tostring(t) "
        "and tostring(t)~=tostring({})");
  CHECK("local t=setmetatable({n=17},{__tostring=function(t) return t.n end}); "
        "return tostring(t)=='17'");
  assert(execute(L,"return tostring(setmetatable({},{__name='Box'}))")==LUA_OK);
  assert(lua_gettop(L)==1 && !strncmp(lua_tostring(L,1),"Box: ",5));
  lua_pop(L,1);
  CHECK("return tonumber('  +1.25 ') == 1.25 and tonumber('0Xap2')==40 and "
        "tonumber('0xFFFFFFFFFFFFFFFF')==-1 and tonumber(9,nil)==9 and "
        "tonumber(nil)==nil and tonumber(false)==nil and tonumber({})==nil and "
        "tonumber('11\\0')==nil and tonumber('nan')==nil");
  CHECK("return tonumber(' -FF ',16)==-255 and tonumber('101',2)==5 and "
        "tonumber('\\v+zZ\\r','36')==1295 and tonumber('000',8)==0 and "
        "tonumber('18446744073709551615',10)==-1 and tonumber('-8000000000000000',16)==1<<63");
  CHECK("return tonumber('',2)==nil and tonumber('2',2)==nil and tonumber('ff\\0',16)==nil "
        "and tonumber('0x10',16)==nil and tonumber('+',10)==nil and tonumber('- 0',10)==nil");
  BAD("return type()","value expected");
  BAD("return tostring()","value expected");
  BAD("return tonumber()","value expected");
  BAD("return tonumber(2,16)","string expected, got number");
  BAD("return tonumber(setmetatable({},{__name='Box'}),10)","string expected, got Box");
  BAD("return tonumber('1',37)","base out of range");
  BAD("return tonumber('1',1.5)","number has no integer representation");
  BAD("return tostring(setmetatable({},{__tostring=function() return {} end}))",
      "'__tostring' must return a string");
}

static void tables(lua_State *L) {
  CHECK("local t,mt={},{}; return setmetatable(t,mt)==t and getmetatable(t)==mt and "
        "setmetatable(t,nil)==t and getmetatable(t)==nil and getmetatable(nil)==nil");
  CHECK("local t=setmetatable({},{__metatable=false}); return getmetatable(t)==false");
  BAD("return setmetatable(setmetatable({},{__metatable=false}),nil)","protected metatable");
  BAD("return setmetatable({},false)","nil or table expected");
  BAD("return setmetatable(nil,{})","table expected");
  BAD("return getmetatable()","value expected");
  CHECK("local mt={__eq=function() return true end}; local a,b=setmetatable({},mt),"
        "setmetatable({},mt); return a==b and not rawequal(a,b) and rawequal(a,a) "
        "and rawequal(3,3.0) and rawequal(nil,nil) and not rawequal(0/0,0/0)");
  CHECK("local t=setmetatable({1,2},{__index=function() return 77 end, "
        "__newindex=function() error('unexpected') end,__len=function() return 9 end}); "
        "return t.x==77 and rawget(t,'x')==nil and rawset(t,'x',5,'extra')==t and "
        "rawget(t,'x')==5 and rawset(t,1.0,nil)==t and rawget(t,1)==nil and "
        "#t==9 and rawlen('a\\0b')==3");
  CHECK("return rawlen(setmetatable({9,8},{__len=function() return 100 end}))==2");
  BAD("return rawequal(nil)","value expected");
  BAD("return rawget({},nil,2),rawget({})","value expected");
  BAD("return rawset({},1)","value expected");
  BAD("return rawset({},nil,2)","table index is nil");
  BAD("return rawset({},0/0,2)","table index is NaN");
  BAD("return rawlen(false)","table or string expected, got boolean");
  BAD("return rawget(setmetatable({},{__name='Box'}).__missing,1)","table expected, got nil");
}

static void iteration(lua_State *L) {
  CHECK("local k,v=next({n=6}); return k=='n' and v==6 and next({})==nil and "
        "select('#',next({}))==1");
  CHECK("local t={1,2,3,n=4,[false]=5}; local k,n=nil,0; repeat local v; k,v=next(t,k); "
        "if k~=nil then n=n+v; t[k]=nil end until k==nil; return n==15 and next(t)==nil");
  CHECK("local t={}; local f,s,i,c=pairs(t); return f==next and s==t and i==nil and "
        "c==nil and select('#',pairs(t))==4");
  CHECK("local t=setmetatable({},{__pairs=function(t) return next,{x=t},nil,nil,'ignored' end}); "
        "for k,v in pairs(t) do return k=='x' and v==t end return false");
  CHECK("local t=setmetatable({},{__pairs=function(t) return 1,2,3,t end}); "
        "local a,b,c,d=pairs(t); return a==1 and b==2 and c==3 and d==t");
  CHECK("local n=0; for i,v in ipairs({3,4,nil,6}) do n=n+i*v end return n==11");
  CHECK("local t=setmetatable({},{__index=function(_,k) if k<4 then return k end end}); "
        "local n=0; for i,v in ipairs(t) do n=n+i*v end return n==14");
  CHECK("local f,t,i=ipairs({[1<<63]=true}); local a,b=f(t,(1<<63)-1); "
        "return a==1<<63 and b==true and i==0 and f==ipairs({}) and select('#',f(t,0))==1");
  BAD("return ipairs()","value expected");
  BAD("return pairs()","value expected");
  BAD("return next({},'absent')","invalid key to 'next'");
  BAD("return next(false)","table expected");
}

static void protection(lua_State *L) {
  CHECK("local a,b,c=assert(0,false,nil); return a==0 and b==false and c==nil and "
        "select('#',assert(true,1,nil))==3");
  CHECK("local a,b=select(-2,1,2,3); return a==2 and b==3 and select('#more',nil,1,nil)==3 "
        "and select('#',select(99,42))==0 and select('2',nil,4)==4");
  BAD("return select(0,'a')","index out of range");
  BAD("return select(-2,'a')","index out of range");
  BAD("return assert()","value expected");
  BAD("assert(false)","assertion failed!");
  CHECK("local t={}; local s,e=pcall(assert,false,t,'ignored'); return not s and rawequal(e,t)");
  CHECK("local s,e=pcall(error); return not s and e=='<no error object>'");
  CHECK("local s,e=pcall(assert,nil,nil); return not s and e=='<no error object>'");
  CHECK("local s,e=pcall(error,false); return not s and e==false");
  CHECK("local s,e=pcall(function() error('a\\0b',0) end); return not s and e=='a\\0b'");
  CHECK("local s,e=pcall(function() error('a') end); return not s and e=='base-probe:1: a'");
  CHECK("local function f() error('bad',2) end\nlocal function g() f() end\n"
        "local s,e=pcall(g); return not s and e=='base-probe:2: bad'");
  CHECK("local s,e=pcall(function() error('raw',99) end); return not s and e=='raw'");
  CHECK("local s,e=pcall(function() assert(false,'oops') end); return not s and e=='base-probe:1: oops'");
  CHECK("local s,a,b,c=pcall(function(...) return ... end,nil,false,7); "
        "return s and a==nil and b==false and c==7 and select('#',pcall(function() end))==1");
  CHECK("local f=setmetatable({},{__call=function(t,x) return t,x end}); "
        "local s,a,b=pcall(f,'x'); return s and a==f and b=='x'");
  CHECK("local t={}; local s,e=xpcall(error,function(o) return {o},5 end,t); "
        "return not s and rawequal(e[1],t)");
  CHECK("local s,e=xpcall(error,function(o) return o==nil end,nil); return not s and e==true");
  CHECK("local s,e=xpcall(error,function() return nil end,42); return not s and e=='<no error object>'");
  CHECK("local s,a,b,c=xpcall(function(...) return ... end,error,nil,5,false); "
        "return s and a==nil and b==5 and c==false");
  CHECK("local n=0; local s,e=xpcall(function() local ok=pcall(error,3); "
        "if not ok then error(99) end end,function(v) n=n+1;return v+1 end); "
        "return not s and e==100 and n==1");
  CHECK("local t={}; local o=setmetatable({},{__tostring=function() error(t) end}); "
        "local s,e=pcall(tostring,o); return not s and e==t");
  CHECK("local s,e=xpcall(error,function(i) if i>0 then error(i-1) end return 'end' end,9); "
        "return not s and e=='end'");
  CHECK("local s,e=xpcall(error,error); return not s and e=='error in error handling'");
  BAD("return pcall()","value expected");
  BAD("return xpcall(function() end,42)","function expected, got number");
  BAD("return error('x',{})","number expected, got table");
}

static void loading(lua_State *L) {
  CHECK("local f=assert(load('return 11,nil,...')); local a,b,c=f(9); "
        "return a==11 and b==nil and c==9");
  CHECK("local env={x=39}; local f=assert(load('return x+3','=custom','t',env)); "
        "collectgarbage(); return f()==42");
  CHECK("local f=assert(load('return _ENV',nil,nil,nil)); return f()==nil");
  CHECK("local parts={'ret','urn ',3,'+4'}; local i=0; local f=assert(load(function() "
        "collectgarbage(); i=i+1; return parts[i] end,nil,'t')); return f()==7 and i==5");
  CHECK("local i=0; local f=assert(load(function() i=i+1; if i==1 then return 'return x' "
        "else return '' end end,'=read','t',{x=18})); return f()==18 and i==2");
  CHECK("local obj={}; local f,e=load(function() error(obj) end); return f==nil and e==obj");
  CHECK("local f,e=load(function() return true end); return f==nil and type(e)=='string'");
  CHECK("local f,e=load('return ('); return f==nil and type(e)=='string'");
  CHECK("local f,e=load('return 0',nil,'b'); return f==nil and type(e)=='string'");
  CHECK("local i=0; local f,e=load(function() i=i+1; if i==1 then return 'return 1' end "
        "end,nil,'b'); return f==nil and type(e)=='string' and i==1");
  CHECK("local f=assert(loadfile('tests/lua/b01.lua','t')); return f()==42");
  CHECK("local f=assert(loadfile('tests/fixtures/b01.luac','b')); return f()==42");
  CHECK("local f,e=loadfile('tests/fixtures/b01.luac','t'); return f==nil and type(e)=='string'");
  CHECK("local f,e=loadfile('tests/fixtures/no-such-file'); return f==nil and type(e)=='string'");
  CHECK("return dofile('tests/lua/b01.lua')==42 and "
        "select('#',dofile('tests/lua/f02-results.lua'))==9");
  CHECK("local a,b=dofile('tests/lua/b03.lua'); return a(3)==42 and b()==42");
  BAD("dofile('tests/fixtures/no-such-file')","cannot open");
  BAD("load('return 42',nil,'tB')","invalid mode");
  BAD("loadfile('tests/lua/b01.lua','B')","invalid mode");
  BAD("load(false)","function expected, got boolean");
  BAD("load('',{})","string expected, got table");
  BAD("loadfile(false)","string expected, got boolean");

  FILE *file=fopen("tests/fixtures/b01.luac","rb");
  assert(file);
  char bytes[1024];
  size_t len=fread(bytes,1,sizeof bytes,file);
  assert(len && feof(file));
  fclose(file);
  lua_pushlstring(L,bytes,len);
  lua_setglobal(L,"bytecode");
  CHECK("local f=assert(load(bytecode,nil,'b',{})); return f()==42");
  CHECK("local n=0; local f=assert(load(function() n=n+1; "
        "if n==1 then return bytecode end end,nil,'b')); return f()==42");
  CHECK("return collectgarbage('count')>0 and collectgarbage('isrunning')");
  CHECK("collectgarbage('stop'); local stopped=not collectgarbage('isrunning'); "
        "local step=collectgarbage('step',0); collectgarbage('restart'); "
        "return stopped and type(step)=='boolean' and collectgarbage('isrunning') "
        "and collectgarbage('collect')==0 and collectgarbage()==0");
  BAD("collectgarbage('bogus')","invalid option");
  BAD("collectgarbage('step',false)","number expected");
  BAD("collectgarbage('param','unknown')","invalid option");
}

static int pieces;
static int reader(lua_State *L) {
  assert(!lua_gettop(L));
  if (pieces++==0) lua_pushliteral(L,"return 42");
  else lua_pushnil(L);
  return 1;
}

static void reader_failures(void) {
  for (size_t step=1;step<=128;step++) {
    Ledger mem={0};
    lua_State *L=lua_newstate(tracked_alloc,&mem,123);
    assert(L && luaopen_base(L)==1);
    lua_pop(L,1);
    lua_getglobal(L,"load"); lua_pushcfunction(L,reader);
    pieces=0;
    mem.fail_at=mem.allocations+step;
    int rc=lua_pcall(L,1,LUA_MULTRET,0);
    mem.fail_at=0;
    int ok=rc==LUA_OK && lua_isfunction(L,1);
    if (!ok) {
      assert(rc==LUA_ERRMEM || (rc==LUA_OK && lua_isnil(L,1) && lua_gettop(L)==2));
      assert(!strcmp(lua_tostring(L,-1),"not enough memory"));
      lua_settop(L,0);
      lua_gc(L,LUA_GCCOLLECT);
      lua_getglobal(L,"load"); lua_pushcfunction(L,reader);
      pieces=0;
      assert(lua_pcall(L,1,LUA_MULTRET,0)==LUA_OK);
    }
    assert(lua_gettop(L)==1 && lua_isfunction(L,1));
    assert(lua_pcall(L,0,1,0)==LUA_OK && lua_tointeger(L,-1)==42);
    lua_close(L);
    assert(!mem.live && !mem.bytes);
    if (ok) {
      assert(step>5);
      return;
    }
  }
  abort();
}

static int many(lua_State *L) {
  assert(lua_gettop(L)==0 && lua_checkstack(L,8192));
  lua_gc(L,LUA_GCCOLLECT);
  for (int i=1;i<=4096;i++) {
    if (i%3) lua_pushinteger(L,i);
    else lua_pushnil(L);
  }
  return 4096;
}
static int fail(lua_State *L) {
  assert(lua_gettop(L)==1 && lua_checkstack(L,32768));
  lua_gc(L,LUA_GCCOLLECT);
  lua_pushvalue(L,1);
  return lua_error(L);
}

static void callbacks(lua_State *L) {
  for (int x=0;x<=1;x++) {
    lua_getglobal(L,x ? "xpcall" : "pcall");
    lua_pushcfunction(L,many);
    if (x) lua_pushcfunction(L,fail);
    assert(lua_pcall(L,1+x,LUA_MULTRET,0)==LUA_OK);
    assert(lua_gettop(L)==4097 && lua_toboolean(L,1));
    for (int i=1;i<=4096;i++) {
      if (i%3) assert(lua_isinteger(L,i+1) && lua_tointeger(L,i+1)==i);
      else assert(lua_isnil(L,i+1));
    }
    lua_settop(L,0);
  }
  lua_pushcfunction(L,fail); lua_setglobal(L,"fail");
  CHECK("local t={}; local s,e=xpcall(fail,function(o) return o end,t); return not s and e==t");
}

static void probe(lua_State *L, const char *code) {
  assert(execute(L,code)==LUA_OK);
  int count=lua_gettop(L);
  values+=count;
  if (dump) {
    printf("%d",count);
    for (int i=1;i<=count;i++) {
      putchar(' ');
      switch (lua_type(L,i)) {
        case LUA_TBOOLEAN: printf("b%d",lua_toboolean(L,i)); break;
        case LUA_TNIL: printf("nil"); break;
        case LUA_TNUMBER:
          if (lua_isinteger(L,i)) printf("i%lld",(long long)lua_tointeger(L,i));
          else printf("f%a",lua_tonumber(L,i));
          break;
        case LUA_TSTRING: {
          size_t n;
          const unsigned char *p=(const unsigned char *)lua_tolstring(L,i,&n);
          printf("s");
          for (size_t j=0;j<n;j++) printf("%02x",p[j]);
          break;
        }
        default: abort();
      }
    }
    putchar('\n');
  }
  lua_settop(L,0);
  lua_gc(L,LUA_GCCOLLECT);
}

static void samples(lua_State *L) {
  probe(L,"return dofile('tests/lua/f02-results.lua')");
  probe(L,"return load('return 42',nil,'b')");
  probe(L,"return loadfile('tests/fixtures/no-such-file')");
  probe(L,"return assert(1,nil,0,true,nil)");
  probe(L,"return select(-3,1,nil,2,3,nil,4)");
  probe(L,"return pcall(assert,false,'literal',42)");
  probe(L,"return pcall(function() error('text') end)");
  probe(L,"return xpcall(error,function(v) return v*3 end,7)");
  probe(L,"return tostring(-0.0), tostring(1.0000000000000002), tostring(1<<63)");
  probe(L,"return tonumber('0xffffffffffffffff'),tonumber('4294967296',10),tonumber('13.2')");
  for (int base=2;base<=36;base++) {
    char code[200];
    snprintf(code,sizeof code,"return tonumber('10',%d),tonumber('  -101\\t',%d),"
             "tonumber('ZZ',%d),tonumber('123456789abcdef123456789abcdef',%d)",
             base,base,base,base);
    probe(L,code);
  }
}

static void allocation_failures(void) {
  for (size_t step=1;step<=128;step++) {
    Ledger mem={0};
    lua_State *L=lua_newstate(tracked_alloc,&mem,12);
    assert(L);
    lua_pushcfunction(L,luaopen_base);
    mem.fail_at=mem.allocations+step;
    int rc=lua_pcall(L,0,1,0);
    mem.fail_at=0;
    if (rc) {
      assert(rc==LUA_ERRMEM && lua_gettop(L)==1);
      assert(!strcmp(lua_tostring(L,-1),"not enough memory"));
      lua_pop(L,1);
      lua_gc(L,LUA_GCCOLLECT);
      lua_pushcfunction(L,luaopen_base);
      assert(lua_pcall(L,0,1,0)==LUA_OK);
    }
    assert(lua_gettop(L)==1 && lua_istable(L,1));
    assert(lua_getfield(L,1,"assert")==LUA_TFUNCTION);
    lua_pushinteger(L,9);
    assert(lua_pcall(L,1,1,0)==LUA_OK && lua_tointeger(L,-1)==9);
    lua_close(L);
    assert(!mem.live && !mem.bytes);
    if (!rc) {
      assert(step>10);
      return;
    }
  }
  abort();
}

int main(int argc,char **argv) {
  dump=argc==2 && !strcmp(argv[1],"--dump");
  Ledger mem={0};
  lua_State *L=lua_newstate(tracked_alloc,&mem,87);
  assert(L && luaopen_base(L)==1 && lua_gettop(L)==1);
  lua_pushglobaltable(L);
  assert(lua_rawequal(L,1,2));
  lua_pop(L,2);
  conversions(L);
  tables(L);
  iteration(L);
  protection(L);
  callbacks(L);
  loading(L);
  CHECK("return select('#',print('base.print',12.25,false,nil))==0");
  samples(L);
  lua_close(L);
  assert(!mem.live && !mem.bytes);
  allocation_failures();
  reader_failures();
  printf("base: %d checks, %d errors, %d values, 4096 results and OOM recovery OK\n",
         checks,errors,values);
}

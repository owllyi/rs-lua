#include "alloc.h"
#include "lauxlib.h"
#include "lualib.h"
#include <float.h>
#include <math.h>
#include <stdio.h>

static int dump;
static int checks, errors, samples;

/* Run this host separately against each library.  With --dump, compare the
 * complete stream including integer tags, signed zero and all finite bits. */
static void sample(lua_State *L, int idx) {
  ++samples;
  if (!dump) return;
  switch (lua_type(L,idx)) {
    case LUA_TNIL: printf(" nil"); break;
    case LUA_TBOOLEAN: printf(" b%d",lua_toboolean(L,idx)); break;
    case LUA_TSTRING: printf(" s%s",lua_tostring(L,idx)); break;
    case LUA_TNUMBER:
      if (lua_isinteger(L,idx)) printf(" i%lld",(long long)lua_tointeger(L,idx));
      else {
        double n=lua_tonumber(L,idx);
        if (isnan(n)) printf(" nan");
        else printf(" f%a",n);
      }
      break;
    default: abort();
  }
}

static void run(lua_State *L, const char *source, const char *reason) {
  assert(lua_gettop(L)==0);
  int status=luaL_loadbufferx(L,source,strlen(source),"=mathlib","t");
  if (status) fprintf(stderr,"load %s: %s\n",source,lua_tostring(L,-1));
  assert(status==LUA_OK);
  status=lua_pcall(L,0,LUA_MULTRET,0);
  if (reason) {
    if (status!=LUA_ERRRUN || !lua_isstring(L,-1) ||
        !strstr(lua_tostring(L,-1),reason))
      fprintf(stderr,"%s: expected '%s', got %s\n",source,reason,
              status ? lua_tostring(L,-1) : "success");
    assert(status==LUA_ERRRUN && lua_gettop(L)==1 && lua_isstring(L,-1));
    assert(strstr(lua_tostring(L,-1),reason));
    ++errors;
  } else {
    if (status || lua_gettop(L)!=1 || !lua_toboolean(L,1))
      fprintf(stderr,"%s: %s\n",source,status ? lua_tostring(L,-1) : "false");
    assert(status==LUA_OK && lua_gettop(L)==1 && lua_isboolean(L,1) && lua_toboolean(L,1));
    ++checks;
  }
  lua_settop(L,0);
  lua_gc(L,LUA_GCCOLLECT);
}

#define CHECK(source) run(L,"local m=math; " source,NULL)
#define BAD(source,reason) run(L,"local m=math; return " source,reason)

static void basic(lua_State *L) {
  CHECK("return m.mininteger==1<<63 and m.maxinteger==m.mininteger-1 and "
        "m.huge==1/0 and m.pi==0x1.921fb54442d18p+1");
  CHECK("return m.abs(m.mininteger)==m.mininteger and "
        "m.abs(-m.maxinteger)==m.maxinteger and m.type(m.abs('-12'))=='float'");
  CHECK("return m.type(1)=='integer' and m.type(1.0)=='float' and "
        "m.type('1')==nil and m.type(nil)==nil and m.type(false)==nil");
  CHECK("return m.tointeger('0xffffffffffffffff')==-1 and "
        "m.tointeger('9223372036854775807')==m.maxinteger and "
        "m.tointeger('-2.0')==-2 and m.tointeger(0x1p63)==nil and "
        "m.tointeger('-2.5')==nil and m.tointeger(nil)==nil and "
        "m.tointeger({})==nil and m.tointeger('13\\0')==nil");
  CHECK("return m.floor(m.maxinteger,0)==m.maxinteger and "
        "m.ceil(m.maxinteger)==m.maxinteger and m.floor(-1.2)==-2 and "
        "m.ceil('-1.2')==-1 and m.type(m.floor(-0x1p63))=='integer' and "
        "m.type(m.ceil(0x1p63))=='float'");
  CHECK("local i,f=m.modf(m.mininteger,2); return i==m.mininteger and "
        "m.type(i)=='integer' and f==0 and m.type(f)=='float'");
  CHECK("local i,f=m.modf(-2.5); return i==-2 and f==-0.5");
  CHECK("local i,f=m.modf(-m.huge); return i==-m.huge and f==0 and 1/f==m.huge");
  CHECK("return m.fmod(m.mininteger,-1)==0 and m.fmod(-7,3)==-1 and "
        "m.fmod(7,-3)==1 and m.type(m.fmod(7,3))=='integer' and "
        "m.type(m.fmod('7',3))=='float' and m.fmod(-7.5,3)==-1.5");
  CHECK("local x=m.fmod(1,0.0); return x~=x");
  CHECK("return m.ult(3,-1) and m.ult(m.maxinteger,m.mininteger) and "
        "not m.ult(-1,1) and not m.ult('2',2.0)");
  CHECK("return m.min(3,1,4)==1 and m.max(3,1,4)==4 and "
        "m.type(m.max(3.0,3))=='float' and m.type(m.min(3,3.0))=='integer' and "
        "m.min('x\\0b','x\\0a')=='x\\0a' and m.max('1','10')=='10'");
  CHECK("return m.max(0x1p53,9007199254740993)==9007199254740993 and "
        "m.min(m.maxinteger,0x1p63)==m.maxinteger and m.min(false)==false");
  CHECK("local nan=0/0; local a,b=m.min(nan,0),m.max(nan,1); "
        "return a~=a and b~=b and m.min(1,nan)==1 and m.max(0,nan)==0 and "
        "1/m.min(-0.0,0.0)==-m.huge and 1/m.max(0.0,-0.0)==m.huge");
  CHECK("local x,y=-9007199254740993,-0x1p53; "
        "return x<y and not (y<=x) and m.max(y,x)==y and m.min(y,x)==x and "
        "m.type(m.min(-0x1p63,m.mininteger))=='float'");
  CHECK("local x,y=2.0,3.0; return (x&y)==2 and (x|y)==3 and (x~y)==1 and "
        "x<<y==16 and y>>x==0 and ~x==-3 and m.type(x&y)=='integer'");
  CHECK("return m.log(1024,2)==10 and m.log(100,10)==2 and m.log(1,nil)==0 and "
        "m.log(9,3)==2 and m.exp(0)==1 and m.sqrt('49')==7");
  CHECK("return m.atan(1,0)==m.pi/2 and m.atan(1,nil)==m.atan(1) and "
        "m.atan(1,-1)==3*m.pi/4 and m.rad(180)==m.pi and m.deg(m.pi)==180");
  CHECK("return m.abs(m.cos(1)^2+m.sin(1)^2-1)<1e-13 and "
        "m.abs(m.tan(m.pi/4)-1)<1e-13 and m.acos(0)==m.asin(1)");
  CHECK("local f,e=m.frexp(-0x1p-1074); return f==-0.5 and e==-1073 and "
        "m.type(f)=='float' and m.type(e)=='integer' and m.ldexp(f,e)==-0x1p-1074");
  CHECK("return m.ldexp(0.5,'2')==2 and m.ldexp(1,0x100000001)==2 and "
        "m.ldexp(1,-1075)==0 and m.ldexp(1,1024)==m.huge");
  BAD("m.type()","value expected");
  BAD("m.tointeger()","value expected");
  BAD("m.abs()","number expected, got no value");
  BAD("m.ceil('abc')","number expected, got string");
  BAD("m.floor({})","number expected, got table");
  BAD("m.fmod(3,0)","zero");
  BAD("m.min()","value expected");
  BAD("m.max()","value expected");
  BAD("m.min(1,'2')","attempt to compare string with number");
  BAD("m.log(3,false)","number expected, got boolean");
  BAD("m.ldexp(3,1.5)","number has no integer representation");
  BAD("m.ult(1.5,2)","number has no integer representation");
}

static void numeric_samples(lua_State *L) {
  static const char *const unary[]={"abs","acos","asin","atan","ceil","cos","deg",
    "exp","tointeger","floor","frexp","log","modf","rad","sin","sqrt","tan","type"};
  static const double values[]={0.0,-0.0,-1.0,1.0,2.5,-9.875,DBL_TRUE_MIN,
    -DBL_TRUE_MIN,DBL_MIN,-DBL_MAX,DBL_MAX,0x1p53,-0x1p63,0x1p63,0x1.fffffffffffffp62,
    INFINITY,-INFINITY,NAN};
  lua_getglobal(L,"math");
  for (size_t i=0;i<sizeof unary/sizeof *unary;i++) {
    for (size_t j=0;j<sizeof values/sizeof *values;j++) {
      assert(lua_getfield(L,1,unary[i])==LUA_TFUNCTION);
      lua_pushnumber(L,values[j]);
      assert(lua_pcall(L,1,LUA_MULTRET,0)==LUA_OK);
      int count=!strcmp(unary[i],"modf") || !strcmp(unary[i],"frexp") ? 2 : 1;
      assert(lua_gettop(L)==1+count);
      if (dump) printf("%s(%a)",unary[i],values[j]);
      for (int k=2;k<=1+count;k++) sample(L,k);
      if (dump) putchar('\n');
      lua_settop(L,1);
    }
  }
  lua_pop(L,1);
}

static void random_checks(lua_State *L) {
  /* Known vector from the low-level test in the Lua 5.5.1 suite. */
  CHECK("local a,b=m.randomseed(1007); return a==1007 and b==0 and "
        "m.random(0)==0x7a7040a5a323c9d6");
  CHECK("m.randomseed(1007,0); return m.random()*0x1p53==0x7a7040a5a323c9d6>>11");
  CHECK("local a,b=m.randomseed('1007',nil,3); return a==1007 and b==0 and "
        "m.random('0')==0x7a7040a5a323c9d6");
  CHECK("local a,b=m.randomseed(-1,'-2'); return a==-1 and b==-2 and m.random(1)==1");
  CHECK("m.randomseed(1007); local x,y=m.randomseed(); local r=m.random(0); "
        "m.randomseed(x,y); return m.type(x)=='integer' and y==0x7a7040a5a323c9d6 and "
        "m.random(0)==r");
  CHECK("m.randomseed(17); m.random(0); expected=m.random(0); m.randomseed(17); return true");
  BAD("m.random(1.5)","number has no integer representation");
  CHECK("return m.random(0)==expected");
  CHECK("m.randomseed(1007); return true");
  BAD("m.randomseed(7,1.5)","number has no integer representation");
  BAD("m.randomseed(nil)","number expected, got nil");
  CHECK("return m.random(0)==0x7a7040a5a323c9d6");
  BAD("m.random(1,2,3)","wrong number of arguments");
  BAD("m.random(-1)","interval is empty");
  BAD("m.random(m.maxinteger,m.mininteger)","interval is empty");
  BAD("m.random(3,nil)","number expected, got nil");

  /* Separate opens own separate streams. The pair of closures from one
   * open keeps its state alive even after dropping the library table. */
  assert(luaopen_math(L)==1);
  assert(lua_getfield(L,1,"random")==LUA_TFUNCTION && lua_getupvalue(L,2,1));
  assert(lua_getfield(L,1,"randomseed")==LUA_TFUNCTION && lua_getupvalue(L,4,1));
  assert(lua_rawequal(L,3,5));
  assert(lua_type(L,3)==LUA_TUSERDATA && lua_rawlen(L,3)==4*sizeof(lua_Unsigned));
  assert(lua_getiuservalue(L,3,1)==LUA_TNONE);lua_pop(L,1);
  lua_pop(L,1); lua_setglobal(L,"seed");
  lua_pop(L,1); lua_setglobal(L,"rand");
  lua_pop(L,1);
  lua_gc(L,LUA_GCCOLLECT);
  CHECK("m.randomseed(3,4); seed(3,4); return m.random(0)==rand(0) and "
        "m.random(19)==rand(19) and m.random()==rand()");
}

static void random_samples(lua_State *L) {
  static const lua_Integer seeds[][2]={
    {0,0}, {1007,0}, {-1,7}, {LUA_MININTEGER,LUA_MAXINTEGER},
    {0x123456789abcdefLL,-0x71564433221100LL}
  };
  static const struct { int count; lua_Integer lo, hi; } ranges[]={
    {0,0,0}, {1,0,0}, {1,1,1}, {1,1,6}, {1,1,32}, {1,1,33},
    {1,1,LUA_MAXINTEGER}, {2,-10,10}, {2,-23,-3},
    {2,LUA_MININTEGER,LUA_MININTEGER}, {2,LUA_MAXINTEGER,LUA_MAXINTEGER},
    {2,LUA_MININTEGER,LUA_MININTEGER+12}, {2,LUA_MAXINTEGER-7,LUA_MAXINTEGER},
    {2,LUA_MININTEGER,0}, {2,LUA_MININTEGER,LUA_MAXINTEGER-1},
    {2,LUA_MININTEGER,LUA_MAXINTEGER}
  };
  lua_getglobal(L,"math");
  for (size_t i=0;i<sizeof seeds/sizeof *seeds;i++) {
    lua_getfield(L,1,"randomseed");
    lua_pushinteger(L,seeds[i][0]); lua_pushinteger(L,seeds[i][1]);
    assert(lua_pcall(L,2,LUA_MULTRET,0)==LUA_OK && lua_gettop(L)==3);
    assert(lua_isinteger(L,2) && lua_tointeger(L,2)==seeds[i][0]);
    assert(lua_isinteger(L,3) && lua_tointeger(L,3)==seeds[i][1]);
    lua_pop(L,2);
    for (int round=0;round<64;round++) {
      if (dump) printf("seed[%zu] round %d",i,round);
      for (size_t j=0;j<sizeof ranges/sizeof *ranges;j++) {
        int n=ranges[j].count;
        lua_Integer lo=ranges[j].lo, hi=ranges[j].hi;
        lua_getfield(L,1,"random");
        if (n==2) lua_pushinteger(L,lo);
        if (n>0) lua_pushinteger(L,hi);
        assert(lua_pcall(L,n,LUA_MULTRET,0)==LUA_OK && lua_gettop(L)==2);
        if (n==0) {
          double v=lua_tonumber(L,2);
          assert(lua_type(L,2)==LUA_TNUMBER && !lua_isinteger(L,2) && 0<=v && v<1);
        } else {
          lua_Integer v=lua_tointeger(L,2);
          assert(lua_isinteger(L,2) && ((n==1 && hi==0) || (lo<=v && v<=hi)));
        }
        sample(L,2);
        lua_pop(L,1);
      }
      if (dump) putchar('\n');
      lua_gc(L,LUA_GCSTEP,(size_t)0);
    }
  }
  lua_pop(L,1);
}

static int comparisons;
static int less(lua_State *L) {
  assert(lua_gettop(L)==2 && lua_checkstack(L,4096 << comparisons));
  ++comparisons;
  lua_gc(L,LUA_GCCOLLECT);
  lua_getfield(L,1,"n");
  lua_getfield(L,2,"n");
  lua_pushboolean(L,lua_tointeger(L,3)<lua_tointeger(L,4));
  return 1;
}

static int fail(lua_State *L) {
  lua_pushvalue(L,2);
  return lua_error(L);
}

static void callbacks(lua_State *L) {
  lua_newtable(L);
  lua_pushcfunction(L,less); lua_setfield(L,1,"__lt");
  lua_pushliteral(L,"Box"); lua_setfield(L,1,"__name");
  const char *names[]={"a","b","c"};
  for (int i=0;i<3;i++) {
    lua_newtable(L);
    lua_pushinteger(L,2-i); lua_setfield(L,2,"n");
    lua_pushvalue(L,1); lua_setmetatable(L,2);
    lua_setglobal(L,names[i]);
  }
  lua_setglobal(L,"mt");
  CHECK("return m.min(b,a,c)==c and m.max(b,a,c)==a");
  assert(comparisons==4);
  BAD("m.sqrt(a)","number expected, got Box");
  lua_getglobal(L,"mt");
  lua_pushcfunction(L,fail); lua_setfield(L,1,"__lt");
  lua_pop(L,1);
  lua_getglobal(L,"a");
  assert(luaL_loadstring(L,"return math.min(a,b)")==LUA_OK);
  assert(lua_pcall(L,0,1,0)==LUA_ERRRUN && lua_rawequal(L,1,-1));
  lua_settop(L,0);
  CHECK("return m.min(9,8)==8");
}

static void allocation_failures(void) {
  for (size_t step=1;step<=128;step++) {
    Ledger mem={0};
    lua_State *L=lua_newstate(tracked_alloc,&mem,300);
    assert(L);
    lua_pushcfunction(L,luaopen_math);
    mem.fail_at=mem.allocations+step;
    int rc=lua_pcall(L,0,1,0);
    mem.fail_at=0;
    if (rc) {
      assert(rc==LUA_ERRMEM && lua_gettop(L)==1);
      assert(!strcmp(lua_tostring(L,-1),"not enough memory"));
      lua_pop(L,1);
      lua_gc(L,LUA_GCCOLLECT);
      lua_pushcfunction(L,luaopen_math);
      assert(lua_pcall(L,0,1,0)==LUA_OK);
    }
    assert(lua_gettop(L)==1 && lua_istable(L,1));
    assert(lua_getfield(L,1,"sqrt")==LUA_TFUNCTION);
    lua_pushinteger(L,4);
    assert(lua_pcall(L,1,1,0)==LUA_OK && lua_tonumber(L,-1)==2);
    lua_close(L);
    assert(!mem.live && !mem.bytes);
    if (!rc) {
      assert(step>10);
      return;
    }
  }
  abort();
}

int main(int argc, char **argv) {
  dump=argc==2 && !strcmp(argv[1],"--dump");
  Ledger mem={0};
  lua_State *L=lua_newstate(tracked_alloc,&mem,2026);
  assert(L && luaopen_math(L)==1 && lua_gettop(L)==1);
  lua_setglobal(L,LUA_MATHLIBNAME);
  basic(L);
  numeric_samples(L);
  random_checks(L);
  random_samples(L);
  callbacks(L);
  lua_close(L);
  assert(!mem.live && !mem.bytes);
  allocation_failures();
  printf("math: %d checks, %d errors, %d values, comparison callbacks and OOM recovery OK\n",
         checks,errors,samples);
}

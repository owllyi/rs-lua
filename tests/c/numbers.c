#include "lua.h"
#include "lauxlib.h"
#include <assert.h>
#include <string.h>
#include <math.h>
#include <stdio.h>
#include <stdint.h>
#include <locale.h>

static void host_locale(lua_State *L) {
  /* Keep the same Lua objects across changes made by the embedding host. */
  lua_pushlstring(L,"x\0\341lo",5);
  lua_pushlstring(L,"x\0amo",5);
  assert(!lua_compare(L,1,2,LUA_OPLT));
  if (setlocale(LC_COLLATE,"pt_BR.iso88591")) {
    assert(lua_compare(L,1,2,LUA_OPLT)==(strcoll("\341lo","amo")<0));
    assert(setlocale(LC_COLLATE,"C"));
  }
  assert(lua_compare(L,2,1,LUA_OPLT));
  lua_settop(L,0);

  if (setlocale(LC_NUMERIC,"pt_BR") && localeconv()->decimal_point[0]==',') {
    const char *tests[]={"0.5","0,5",".5",",5","  +.5  ","0x.8","0x,8"};
    for (size_t i=0;i<sizeof(tests)/sizeof(*tests);++i) {
      assert(lua_stringtonumber(L,tests[i])==strlen(tests[i])+1);
      assert(lua_tonumber(L,-1)==0.5 && !lua_isinteger(L,-1));
      lua_pop(L,1);
    }
    assert(!lua_stringtonumber(L,"1.2,3"));
    assert(!lua_stringtonumber(L,"1,2.3"));
    char bound[202];
    memset(bound,' ',199);
    memcpy(bound+199,".5",3);
    assert(!lua_stringtonumber(L,bound));
    assert(lua_stringtonumber(L,bound+1)==201 && lua_tonumber(L,-1)==0.5);
    lua_pop(L,1);
    lua_pushnumber(L,2.0);
    assert(!strcmp(lua_tostring(L,-1),"2,0"));
    lua_pop(L,1);
  }
  assert(setlocale(LC_NUMERIC,"C"));
  assert(!lua_stringtonumber(L,"0,5"));
}

static int badkey(lua_State *L){
  lua_pushnumber(L,NAN);
  lua_pushinteger(L,42);
  lua_rawset(L,1);
  return 0;
}
static void check(lua_State *L) {
  char buf[LUA_N2SBUFFSZ]={0};
  assert(lua_isstring(L,-1) && lua_isnumber(L,-1));
  int isint;
  lua_Integer v=lua_tointegerx(L,-1,&isint);
  unsigned n=lua_numbertocstring(L,-1,buf);
  assert(n==strlen(buf)+1 && lua_type(L,-1)==LUA_TNUMBER);
  printf("%d %a %d %lld %s\n",lua_isinteger(L,-1),lua_tonumber(L,-1),isint,(long long)v,buf);
  assert(!strcmp(lua_tostring(L,-1),buf) && lua_type(L,-1)==LUA_TSTRING);
  lua_pop(L,1);
}
int main(void){
  lua_State *L=luaL_newstate();assert(L);
  host_locale(L);
  for(int t=LUA_TNONE;t<LUA_NUMTYPES;t++) puts(lua_typename(L,t));
  const char *tests[]={"0","  +001   ","0x10000000000000001","0xffffffffffffffff",
    "-9223372036854775808","9223372036854775807","9223372036854775808","9007199254740993",
    "1.23e4","-.5","0x1.8p+2","-0.0","1e-300","1e400","0x","NaN","inf","","0x1p","23x"};
  for(size_t i=0;i<sizeof(tests)/sizeof(*tests);i++){
    size_t size=lua_stringtonumber(L,tests[i]);
    printf("%zu ",size);
    if(!size){puts("invalid");continue;}
    assert(size==strlen(tests[i])+1);
    check(L);
  }
  uint64_t seed=551;
  for(int i=0;i<1000;++i){
    seed=seed*UINT64_C(6364136223846793005)+1;
    double n;memcpy(&n,&seed,sizeof(n));
    if(isfinite(n)){lua_pushnumber(L,n);check(L);}
  }
  for(int op=LUA_OPADD;op<=LUA_OPBNOT;++op){
    for(int i=0;i<3;i++){
      const lua_Integer a[]={-7,INT64_MIN,15};
      const lua_Integer b[]={3,-1,-4};
      lua_pushinteger(L,a[i]);
      if(op<LUA_OPUNM)lua_pushinteger(L,b[i]);
      lua_arith(L,op);
      check(L);
    }
  }
  lua_pushlstring(L,"12\0x",4);assert(!lua_isnumber(L,-1));lua_pop(L,1);
  lua_pushinteger(L,9007199254740993LL);lua_pushnumber(L,9007199254740992.0);
  assert(!lua_rawequal(L,1,2));lua_settop(L,0);
  lua_pushboolean(L,0);lua_pushboolean(L,7);lua_pushinteger(L,0);
  assert(!lua_toboolean(L,1) && lua_toboolean(L,2) && lua_toboolean(L,3));
  lua_settop(L,0);
  lua_newtable(L);
  lua_pushnumber(L,2.0);lua_pushinteger(L,8);lua_rawset(L,1);
  assert(lua_rawgeti(L,1,2)==LUA_TNUMBER && lua_tointeger(L,-1)==8);lua_pop(L,1);
  lua_pushnumber(L,2.5);lua_pushinteger(L,9);lua_rawset(L,1);
  lua_pushnumber(L,2.5);assert(lua_rawget(L,1)==LUA_TNUMBER && lua_tointeger(L,-1)==9);lua_pop(L,1);
  lua_pushcfunction(L,badkey);lua_pushvalue(L,1);
  assert(lua_pcall(L,1,0,0)==LUA_ERRRUN && lua_type(L,-1)==LUA_TSTRING);
  lua_close(L);
}

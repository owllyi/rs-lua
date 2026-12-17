#include "alloc.h"
#include "lauxlib.h"
#include <stdio.h>

static const char *const ops[]={"__add","__sub","__mul","__mod","__pow","__div",
  "__idiv","__band","__bor","__bxor","__shl","__shr","__unm","__bnot",
  "__len","__eq","__lt","__le"};
static const char *const sym[]={"+","-","*","%","^","/","//","&","|","~","<<",">>","-","~"};
static int event, first, second, which, calls;
static int kind(lua_State *L,int idx){
  if(lua_istable(L,idx)) {
    lua_getfield(L,idx,"id");int n=(int)lua_tointeger(L,-1);lua_pop(L,1);return n;
  }
  if(lua_isinteger(L,idx)) return (int)lua_tointeger(L,idx);
  return 5000+(int)lua_tonumber(L,idx);
}
static int op(lua_State *L) {
  calls++;
  assert(lua_gettop(L)==2);
  event=(int)lua_tointeger(L,lua_upvalueindex(1));
  which=(int)lua_tointeger(L,lua_upvalueindex(2));
  assert(lua_checkstack(L,400+calls*2));
  lua_gc(L,LUA_GCCOLLECT);
  first=kind(L,1);second=kind(L,2);
  if(event==14) lua_pushliteral(L,"size");
  else if(event>=15) lua_pushinteger(L,0); /* zero is true in Lua */
  else lua_pushinteger(L,event+42);
  return 1;
}
static void install(lua_State *L,const char *name,int id) {
  lua_newtable(L);lua_pushinteger(L,id);lua_setfield(L,-2,"id");
  lua_newtable(L);
  for(int i=0;i<18;i++){
    lua_pushinteger(L,i);lua_pushinteger(L,id);lua_pushcclosure(L,op,2);
    lua_setfield(L,-2,ops[i]);
  }
  lua_setmetatable(L,-2);lua_setglobal(L,name);
}
static void run(lua_State *L,const char *expression,int e,int owner,int x,int y){
  char code[128];snprintf(code,sizeof(code),"return %s",expression);
  int before=calls;
  assert(luaL_loadstring(L,code)==LUA_OK);
  int rc=lua_pcall(L,0,1,0);
  if(rc || calls!=before+1 || e!=event || x!=first || y!=second || owner!=which)
    fprintf(stderr,"%s rc=%d, %d %d %d %d\n",code,rc,event,which,first,second);
  assert(!rc && calls==before+1 && e==event && x==first && y==second && owner==which);
  if(e==14)assert(!strcmp(lua_tostring(L,-1),"size"));
  else if(e>=15)assert(lua_toboolean(L,-1));
  else assert(lua_tointeger(L,-1)==e+42);
  lua_pop(L,1);
}
static int fail(lua_State *L) {lua_pushvalue(L,1);return lua_error(L);}
static int arith(lua_State *L) {
  lua_pushinteger(L,1);lua_arith(L,LUA_OPADD);return 1;
}
static void integer_loops(lua_State *L){
  /* Compare a guarded numeric for loop with the same register updates
   * in a while loop. Include negative and oversize shift counts. */
  const char *src=
    "local x,y,z,t=17,0,0,{v=17};"
    "for i=-80,80 do "
    "  x=((~x~i)&255) | (1<<i);"
    "  y=(x<<7) | (x>>57);"
    "  t.v=(y>>i)~(x<<i);z=t.v "
    "end;"
    "local a,b,c,j=17,0,0,-80;"
    "while j<=80 do "
    "  a=((~a~j)&255) | (1<<j);"
    "  b=(a<<7) | (a>>57);"
    "  c=(b>>j)~(a<<j);j=j+1 "
    "end;"
    "return x==a and y==b and z==c and t.v==c";
  assert(luaL_dostring(L,src)==LUA_OK && lua_toboolean(L,-1));
  lua_pop(L,1);
  /* Compare wrapping integer arithmetic and both immediate and constant forms. */
  const char *arithmetic=
    "local x,y,z=0x8000000000000000,0x7fffffffffffffff,-3;"
    "local a,b,c,j=x,y,z,-80;"
    "for i=-80,80 do "
    "  x=-x+i*y; y=y-127; z=(z*17+x)-y+0x100000000 "
    "end;"
    "while j<=80 do "
    "  a=-a+j*b; b=b-127; c=(c*17+a)-b+0x100000000; j=j+1 "
    "end;"
    "return x==a and y==b and z==c";
  assert(luaL_dostring(L,arithmetic)==LUA_OK && lua_toboolean(L,-1));
  lua_pop(L,1);
  /* A value read again after a tag change cannot stay in an integer loop. */
  assert(luaL_dostring(L,"local x,y=1,0;for i=1,80 do y=-(x*i);x=0.5 end;return y")==LUA_OK);
  assert(!lua_isinteger(L,-1) && lua_tonumber(L,-1)==-40.0);
  lua_pop(L,1);
  assert(luaL_loadstring(L,"local x,y=1,0;for i=1,80 do y=x&i;x=2.5 end;return y")==LUA_OK);
  assert(lua_pcall(L,0,1,0)==LUA_ERRRUN);
  assert(strstr(lua_tostring(L,-1),"no integer representation"));
  lua_pop(L,1);
}
int main(void) {
  Ledger mem={0};lua_State *L=lua_newstate(tracked_alloc,&mem,34);assert(L);
  integer_loops(L);
  install(L,"a",101);install(L,"b",102);
  for(int i=0;i<14;i++){
    char expr[32];
    if(i<12) {
      snprintf(expr,sizeof(expr),"a %s b",sym[i]);run(L,expr,i,101,101,102);
      snprintf(expr,sizeof(expr),"b %s 7",sym[i]);run(L,expr,i,102,102,7);
      snprintf(expr,sizeof(expr),"7 %s a",sym[i]);run(L,expr,i,101,7,101);
      snprintf(expr,sizeof(expr),"a %s 301",sym[i]);run(L,expr,i,101,101,301);
      snprintf(expr,sizeof(expr),"301 %s b",sym[i]);run(L,expr,i,102,301,102);
    } else {
      snprintf(expr,sizeof(expr),"%s a",sym[i]);run(L,expr,i,101,101,101);
    }
    lua_getglobal(L,"a");
    if(i<12)lua_pushinteger(L,9);
    int old=calls;lua_arith(L,i);
    assert(calls==old+1 && i==event && which==101 && first==101 && second==(i<12?9:101));
    assert(lua_gettop(L)==1 && lua_tointeger(L,-1)==42+i);lua_pop(L,1);
  }
  run(L,"#a",14,101,101,101);
  run(L,"a==b",15,101,101,102);
  run(L,"{}==a",15,101,0,101);
  run(L,"a<b",16,101,101,102);
  run(L,"a>=b",17,102,102,101);
  run(L,"a<=7.0",17,101,101,5007);
  run(L,"a>7.0",16,101,5007,101);
  run(L,"a>7",16,101,7,101);
  lua_getglobal(L,"a");lua_getglobal(L,"b");
  int before=calls;
  assert(lua_compare(L,1,1,LUA_OPEQ) && !lua_rawequal(L,1,2));
  assert(!lua_compare(L,1,3,LUA_OPEQ) && !lua_rawlen(L,1) && calls==before);
  assert(lua_compare(L,1,2,LUA_OPEQ) && event==15);
  assert(lua_compare(L,1,2,LUA_OPLT) && event==16);
  assert(lua_compare(L,2,1,LUA_OPLE) && event==17 && which==102);
  lua_len(L,2);assert(lua_gettop(L)==3 && !strcmp(lua_tostring(L,-1),"size"));
  lua_pop(L,3);
  assert(luaL_dostring(L,"return {__add=function(x,y) return x.id+y end}")==0);
  lua_getglobal(L,"a");lua_pushvalue(L,1);lua_setmetatable(L,2);
  lua_pushinteger(L,4);lua_arith(L,LUA_OPADD);
  assert(lua_tointeger(L,-1)==105);
  lua_settop(L,0);
  lua_getglobal(L,"a");assert(lua_getmetatable(L,1));
  lua_pushcfunction(L,fail);lua_setfield(L,2,"__add");lua_pop(L,1);
  lua_pushcfunction(L,arith);lua_pushvalue(L,1);
  assert(lua_pcall(L,1,1,0)==LUA_ERRRUN && lua_rawequal(L,1,-1));lua_pop(L,1);
  assert(luaL_loadstring(L,"return a+1")==LUA_OK);
  assert(lua_pcall(L,0,1,0)==LUA_ERRRUN && lua_rawequal(L,1,-1));lua_pop(L,1);
  assert(luaL_dostring(L,"return 6*7")==0 && lua_tointeger(L,-1)==42);
  lua_close(L);assert(!mem.bytes && !mem.live);
  printf("TM03 %d operator callbacks, original operands, comparison and length OK\n",calls);
}

/* Reference-only probe. No private C headers enter the Rust build. */
#include "lprefix.h"
#include "lua.h"
#include "lauxlib.h"
#include "lstate.h"
#include "ldebug.h"
#include <stdio.h>
#include <assert.h>

static void tick(lua_State *L, lua_Debug *ar) {
  (void)ar;
  CallInfo *ci = L->ci;
  const Instruction *ip = ci->u.l.savedpc - 1;
  int pc = (int)(ip - ci_func(ci)->p->code);
  printf("%d %08x",pc,(unsigned)*ip);
  if (pc>=2) {
    const TValue *r0=s2v(ci->func.p+1);
    if (ttisinteger(r0)) printf(" R0=%lld",(long long)ivalue(r0));
  }
  putchar('\n');
}
int main(int argc,char **argv) {
  assert(argc==2);
  lua_State *L=luaL_newstate();
  assert(L && luaL_loadfilex(L,argv[1],"b")==LUA_OK);
  lua_sethook(L,tick,LUA_MASKCOUNT,1);
  assert(lua_pcall(L,0,LUA_MULTRET,0)==LUA_OK);
  assert(lua_gettop(L)==1 && lua_isinteger(L,1));
  printf("result 1 int %lld\n",(long long)lua_tointeger(L,1));
  lua_close(L);
}

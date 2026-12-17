#include "lauxlib.h"
#include "lualib.h"
#include <assert.h>
#include <stdbool.h>
#include <stdio.h>
#ifdef REFERENCE_STACK
#include "lstate.h"
#else
extern size_t rs_test_stacklevel(const lua_State *, bool);
#endif

static unsigned probes;
static int level(lua_State *L) {
#ifdef REFERENCE_STACK
  size_t top = L->top.p - L->stack.p;
  size_t capacity = stacksize(L);
#else
  size_t top = rs_test_stacklevel(L, false);
  size_t capacity = rs_test_stacklevel(L, true);
#endif
  assert(top > (size_t)lua_gettop(L) && top <= capacity);
  probes++;
  lua_pushinteger(L, (lua_Integer)top);
  lua_pushinteger(L, (lua_Integer)capacity);
  return 2;
}

int main(int argc, char **argv) {
  assert(argc == 2);
  lua_State *L = luaL_newstate();
  assert(L);
  luaL_openlibs(L);
  lua_newtable(L);
  lua_pushcfunction(L, level);
  lua_setfield(L, -2, "stacklevel");
  lua_setglobal(L, "T");
  if (luaL_dofile(L, argv[1])) {
    fprintf(stderr, "%s\n", lua_tostring(L, -1));
    return 1;
  }
  assert(probes > 38 && lua_gettop(L) == 0);
  printf("stack probes %u\n", probes);
  lua_close(L);
}

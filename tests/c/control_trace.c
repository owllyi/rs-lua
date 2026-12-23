/* Count-hook snapshot for the same official binary, with and without
 * suspension. Private C headers are used only by the reference host. */
#ifdef REFERENCE_CONTROL
#include "lprefix.h"
#include "lstate.h"
#include "ldebug.h"
#include "lopcodes.h"
#endif
#include "lua.h"
#include "lauxlib.h"
#include "lualib.h"
#include <assert.h>
#include <inttypes.h>
#include <stdio.h>
#include <string.h>

#ifdef REFERENCE_CONTROL
static int snapshot(lua_State *L, int64_t out[8]) {
  CallInfo *ci = L->ci;
  Proto *p = ci_func(ci)->p;
  const Instruction *ip = ci->u.l.savedpc - 1;
  int depth = 0;
  for (CallInfo *c=ci; c != &L->base_ci; c=c->previous)
    depth += isLua(c) != 0;
  out[0] = p->linedefined;
  out[1] = depth;
  out[2] = ip - p->code;
  out[3] = GET_OPCODE(*ip);
  out[4] = ci->func.p + 1 - L->stack.p;
  out[5] = L->top.p - L->stack.p;
  out[6] = out[4] + p->maxstacksize;
  out[7] = get_nresults(ci->callstatus);
  return 1;
}
#else
extern int rs_test_control_frame(lua_State *, int64_t *);
#define snapshot rs_test_control_frame
#endif

static int tick, interval, coverage;
static int previous;
static int64_t nextpc;
static unsigned counts[85];
/* Lua 5.5.1 opcode numbers, shared by both test hosts. */
static unsigned char fetched[85];
static int64_t origin;
static void watch(lua_State *T, lua_Debug *ar) {
  int64_t f[8];
  assert(ar->event == LUA_HOOKCOUNT && snapshot(T, f));
  assert(f[3] >= 0 && f[3] < 85);
  fetched[f[3]] = 1;
  if (coverage) {
    assert(f[3] != 84);  /* Not a standalone dispatch. */
    /* EXTRAARG is consumed by LOADKX between consecutive count events.
     * The generated constants chunk has no calls during that sequence. */
    if (previous == 4) {
      assert(f[2] == nextpc);
      ++counts[84];
    }
    previous = (int)f[3];
    nextpc = f[2] + 2;
    ++counts[previous];
    if (!tick) assert(f[2] == 1);
    ++tick;
    return;
  }
  if (!tick) origin = f[4];
  printf("F %d", ++tick);
  for (int i=0; i<8; ++i)
    printf(" %" PRId64, f[i] - ((i >= 4 && i <= 6) ? origin : 0));
  putchar('\n');
  if (interval && tick % interval == 0)
    assert(lua_yield(T, 0) == 0);
}

int main(int argc, char **argv) {
  int activation = argc == 3 && strcmp(argv[2],"activation") == 0;
  coverage = argc == 3 && strcmp(argv[2],"coverage") == 0;
  assert(argc == 2 || activation || coverage);
  lua_State *L = luaL_newstate();
  assert(L);
  luaL_openlibs(L);
  if (coverage) {
    assert(luaL_loadfilex(L, argv[1], "b") == LUA_OK);
    lua_sethook(L, watch, LUA_MASKCOUNT, 1);
    int status = lua_pcall(L, 0, 1, 0);
    if (status) fprintf(stderr,"%s\n",lua_tostring(L,-1));
    assert(status == LUA_OK && lua_isinteger(L,-1) && lua_tointeger(L,-1)==1);
    assert(tick > 0 && previous != 4);
    for (int i=0; i<85; ++i) printf("%d %u\n", i, counts[i]);
    lua_close(L);
    return 0;
  }
  for (int n=activation ? -1 : 0; n<=2; ++n) {
    lua_State *T = lua_newthread(L);
    assert(T && luaL_loadfilex(T, argv[1], "b") == LUA_OK);
    interval = n == 2 ? 1 : n == 1 ? 7 : 0;
    tick = 0;
    for (int i=0; i<85; ++i) fetched[i] = 0;
    int yields = 0;
    if (n >= 0) lua_sethook(T, watch, LUA_MASKCOUNT, 1);
    int status, count;
    do {
      status = lua_resume(T, L, 0, &count);
      if (status == LUA_YIELD) {
        ++yields;
        printf("Y %d %d\n", tick, count);
        assert(count == 0 && tick < 5000);
        assert(lua_checkstack(T, 512));
        lua_gc(L, LUA_GCCOLLECT);
      }
    } while (status == LUA_YIELD);
    if (status != LUA_OK) fprintf(stderr,"%s\n",lua_tostring(T,-1));
    assert(status == LUA_OK && count == 1 && lua_isinteger(T,-1));
    /* Equal traces alone cannot detect a shared loss of coverage. */
    assert(lua_tointeger(T,-1) == (activation ? 43 : 50));
    assert(yields == 5 + (interval ? tick / interval : 0));
    if (!activation) {
      for (int op=56; op<=67; ++op) assert(fetched[op]);
      for (int op=73; op<=77; ++op) assert(fetched[op]);
    }
    else if (n >= 0) {
      assert(fetched[54] && fetched[55]);
      for (int op=68; op<=72; ++op) assert(fetched[op]);
      assert(fetched[80] && fetched[81] && !fetched[83]);
    }
    printf("R %d %" PRId64 "\n", tick, (int64_t)lua_tointeger(T,-1));
    lua_pop(L,1);
  }
  lua_close(L);
  return 0;
}

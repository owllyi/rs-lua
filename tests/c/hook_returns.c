/* Compare result transfer metadata with the values visible after moving,
 * trimming and padding results. tracked_alloc always moves on growth. */
#include "alloc.h"
#include "lauxlib.h"
#include <stdint.h>
#include <stdio.h>

static int current, observed, extra;
static uint64_t digest;

static int variable(lua_State *L) {
  int count = (int)lua_tointeger(L, 1);
  assert(count == current && 0 <= count && count <= 48);
  assert(lua_checkstack(L, count + extra));
  for (int i = 0; i < count; ++i) lua_pushinteger(L, 101 + i);
  return count;
}

static void observe(lua_State *L, lua_Debug *ar) {
  assert(ar->event == LUA_HOOKRET && lua_getinfo(L, "fr", ar));
  int match = lua_tocfunction(L, -1) == variable;
  lua_pop(L, 1);
  if (!match) return;
  ++observed;
  assert(ar->ntransfer == current);
  assert(lua_checkstack(L, 2500 + extra));
  for (int i = 0; i < current; ++i) {
    assert(lua_getlocal(L, ar, ar->ftransfer + i));
    assert(lua_isinteger(L, -1) && lua_tointeger(L, -1) == 101 + i);
    lua_pop(L, 1);
  }
  digest = digest * 131 + ar->ftransfer + ar->ntransfer;
}

static void check(lua_State *L, int hooks, int prefix, int keep, int wanted) {
  observed = 0;
  lua_pushvalue(L, 1);
  lua_pushcfunction(L, variable);
  lua_pushinteger(L, current);
  assert(lua_pcall(L, 2, wanted, 0) == LUA_OK && observed == hooks);
  int n = wanted == LUA_MULTRET ? prefix + keep : wanted;
  assert(lua_gettop(L) == 1 + n);
  for (int i = 0; i < n; ++i) {
    int a = i - prefix;
    if (a < 0) assert(lua_tointeger(L, i + 2) == 77);
    else if (a < keep && a < current)
      assert(lua_isinteger(L, i + 2) && lua_tointeger(L, i + 2) == 101 + a);
    else assert(lua_isnil(L, i + 2));
    digest = digest * 131 + lua_tointeger(L, i + 2);
  }
  lua_settop(L, 1);
}

int main(void) {
  static const int actual[] = {0, 1, 2, 4, 16, 48};
  static const int wanted[] = {0, 1, 2, 5, LUA_MULTRET};
  static const struct { const char *body; int keep, prefix; } cases[] = {
    {"f(n); return", 0, 0},
    {"local a=f(n); return a", 1, 0},
    {"local a,b,c,d=f(n); return a,b,c,d", 4, 0},
    {"return f(n)", LUA_MULTRET, 0},
    {"return 77,f(n)", LUA_MULTRET, 1},
  };
  int trials = 0;
  for (int hooks = 0; hooks < 2; ++hooks) {
    for (int relay = 0; relay < 2; ++relay) {
      Ledger ledger = {0};
      lua_State *L = lua_newstate(tracked_alloc, &ledger, 83);
      assert(L);
      if (hooks) lua_sethook(L, observe, LUA_MASKRET, 0);
      for (size_t j = 0; j < sizeof(cases)/sizeof(cases[0]); ++j) {
        char code[256];
        snprintf(code, sizeof(code), "local c,n=...; local f=%s; %s",
                 relay ? "function(x) return c(x) end" : "c", cases[j].body);
        assert(luaL_loadstring(L, code) == LUA_OK);
        for (size_t k = 0; k < sizeof(actual)/sizeof(actual[0]); ++k) {
          current = actual[k];
          int keep = cases[j].keep == LUA_MULTRET ? current : cases[j].keep;
          for (size_t w = 0; w < sizeof(wanted)/sizeof(wanted[0]); ++w) {
            extra = trials + 12;
            check(L, hooks, cases[j].prefix, keep, wanted[w]);
            ++trials;
          }
        }
        lua_settop(L, 0);
        lua_gc(L, LUA_GCCOLLECT);
      }
      lua_close(L);
      assert(!ledger.bytes && !ledger.live);
    }
  }
  assert(trials == 600);
  printf("%d return combinations, digest %016llx\n", trials, (unsigned long long)digest);
  return 0;
}

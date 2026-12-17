#include "lua.h"
#include "lauxlib.h"
#include "lualib.h"
#include <assert.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

/* Watch the lifetime of the state, weak hook table and every child thread. */
typedef struct { size_t bytes, live; } Ledger;

static void *tracked(void *ud, void *p, size_t old, size_t n) {
  Ledger *a = ud;
  if (p) {
    assert(a->live && a->bytes >= old);
    a->bytes -= old;
    a->live--;
  }
  if (!n) {
    free(p);
    return NULL;
  }
  void *q = realloc(p, n);
  assert(q);
  a->live++;
  a->bytes += n;
  return q;
}

static int count;
static int tick(lua_State *L) { (void)L; return 0; }

static int captured(lua_State *L) {
  assert(lua_gettop(L) == 2);
  assert(lua_type(L, 1) == LUA_TSTRING);
  assert(!strcmp(lua_tostring(L, 1), "call") && lua_isnil(L, 2));
  count++;
  return 0;
}

int main(int argc, char **argv) {
  const char *file = argc > 1 ? argv[1] : "tests/lua/hook_lookup.lua";
  for (unsigned i = 0; i < 16; i++) {
    unsigned seed = i * 0x9e3779b9u;
    Ledger a = {0};
    count = 0;
    lua_State *L = lua_newstate(tracked, &a, seed);
    assert(L);
    luaL_openselectedlibs(L, LUA_GLIBK | LUA_DBLIBK | LUA_COLIBK, 0);
    lua_register(L, "tick", tick);
    lua_register(L, "captured", captured);
    int status = luaL_loadfilex(L, file, "t");
    if (status == LUA_OK) {
      lua_pushboolean(L, i < 4);
      status = lua_pcall(L, 1, LUA_MULTRET, 0);
    }
    if (status != LUA_OK) {
      fprintf(stderr, "seed %u, status %d, %s\n", seed, status, lua_tostring(L, -1));
      lua_close(L);
      return 1;
    }
    assert(count == 2 && lua_gettop(L) == 7);
    printf("%u", seed);
    for (int j = 1; j <= 7; j++) {
      assert(lua_isinteger(L, j));
      printf(" %lld", (long long)lua_tointeger(L, j));
    }
    printf(" %d\n", count);
    lua_close(L);
    assert(!a.live && !a.bytes);
  }
  return 0;
}

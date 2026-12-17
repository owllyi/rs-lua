/* One fault per real allocation made while opening a module. Check the
 * values stored through the API after collection and after reuse of a
 * released reference. The loader must not be restarted by an inner retry. */
#include "emergency_track.h"
#include "lauxlib.h"
#include <stdio.h>

static const char module[] = "test:module:registration:long-name:0123456789";
static const char meta[] = "test:metatable:registration:long-name:0123456789";
typedef struct { Fault fault; int starts; } Context;

static int bound(lua_State *L) {
  lua_pushvalue(L, lua_upvalueindex(1));
  lua_pushvalue(L, lua_upvalueindex(2));
  return 2;
}

static int loader(lua_State *L) {
  static const luaL_Reg fields[] = {
      {"get", bound}, {"other", bound}, {"placeholder", NULL}, {NULL, NULL}
  };
  void *ud = NULL;
  assert(lua_getallocf(L, &ud) == fault_alloc);
  Context *ctx = ud;
  ++ctx->starts;
  assert(lua_gettop(L) == 1 && !strcmp(lua_tostring(L, 1), module));
  lua_newtable(L);
  lua_pushvalue(L, 2);
  lua_pushinteger(L, 527);
  luaL_setfuncs(L, fields, 2);
  assert(lua_gettop(L) == 2);
  luaL_newmetatable(L, meta);
  lua_pop(L, 1);
  luaL_setmetatable(L, meta);
  lua_newtable(L);
  int ids[6];
  for (int i = 0; i < 6; ++i) {
    lua_pushvalue(L, 2);
    ids[i] = luaL_ref(L, 3);
    assert(ids[i] > 1);
  }
  for (int i = 5; i >= 0; --i) luaL_unref(L, -1, ids[i]);
  for (int i = 0; i < 6; ++i) {
    lua_pushvalue(L, 2);
    assert(luaL_ref(L, -2) == ids[i]);
  }
  assert(lua_rawgeti(L, -1, ids[5]) == LUA_TTABLE && lua_rawequal(L, -1, 2));
  lua_pop(L, 2);
  return 1;
}

static int open_module(lua_State *L) {
  luaL_requiref(L, module, loader, 1);
  return 1;
}

static size_t trial(int gen, size_t at, int budget) {
  Context ctx = {0};
  lua_State *L = lua_newstate(fault_alloc, &ctx, 902);
  assert(L && lua_checkstack(L, 128));
  lua_gc(L, LUA_GCSTOP);
  if (gen) lua_gc(L, LUA_GCGEN);
  lua_gc(L, LUA_GCCOLLECT);
  lua_pushcfunction(L, open_module);
  arm(L, &ctx.fault, at, budget);
  int status = lua_pcall(L, 0, 1, 0);
  ctx.fault.active = 0;
  Request r = ctx.fault.req;
  int expected = budget == 2 ? LUA_ERRMEM : LUA_OK;
  if (status != expected || (budget && !observed_retry(&ctx.fault))) {
    fprintf(stderr, "gen %d fault %zu/%d tag %zu size %zu status %d retry %d swept %d\n",
            gen, at, budget, r.old, r.size, status, r.retries, ctx.fault.discarded);
    abort();
  }
  assert(ctx.starts <= 1 && lua_gettop(L) == 1);
  if (status != LUA_OK) {
    assert(!strcmp(lua_tostring(L, 1), "not enough memory"));
    lua_pop(L, 1);
    lua_pushcfunction(L, open_module);
    assert(lua_pcall(L, 0, 1, 0) == LUA_OK);
  } else assert(ctx.starts == 1);
  lua_gc(L, LUA_GCCOLLECT);
  assert(lua_getglobal(L, module) == LUA_TTABLE && lua_rawequal(L, 1, 2));
  assert(luaL_getmetafield(L, 1, "__name") == LUA_TSTRING && !strcmp(lua_tostring(L, -1), meta));
  assert(lua_getfield(L, 1, "placeholder") == LUA_TBOOLEAN && !lua_toboolean(L, -1));
  assert(lua_getfield(L, 1, "get") == LUA_TFUNCTION && lua_pcall(L, 0, 2, 0) == LUA_OK);
  assert(lua_rawequal(L, 1, -2) && lua_tointeger(L, -1) == 527);
  lua_close(L);
  assert(ctx.fault.discarded == 1 && !ctx.fault.ledger.bytes && !ctx.fault.ledger.live);
  return r.requests;
}

int main(void) {
  size_t trials = 0;
  for (int gen = 0; gen <= 1; ++gen) {
    size_t total = trial(gen, 0, 0);
    assert(total > 8 && total <= 96);
    ++trials;
    for (size_t i = 1; i <= total; ++i)
      for (int j = 1; j <= 2; ++j) {
        trial(gen, i, j);
        ++trials;
      }
  }
  printf("module loading, bound functions and reference reuse: %zu trials OK\n", trials);
}

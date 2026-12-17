/* Force a growth failure in a live reader/writer, not just at API entry. */
#include "alloc.h"
#include "lauxlib.h"
#include <stdio.h>

enum scenario { READ, WRITE, END_WRITE, NESTED, EARLY };
static enum scenario scenario;
static Ledger mem;
static int pieces, hits;

static void deny_growth(lua_State *L) {
  assert(!mem.fail_at && ++hits == 1);
  mem.fail_at = mem.allocations + 1;
  lua_createtable(L, 4096, 0);
  abort();
}

static const char *reader(lua_State *L, void *ud, size_t *n) {
  (void)ud;
  if (++pieces == 1) {
    *n = 7;
    return "return ";
  }
  deny_growth(L);
  return NULL;
}

static int writer(lua_State *L, const void *p, size_t n, void *ud) {
  (void)n; (void)ud;
  if ((scenario == END_WRITE || scenario == NESTED) && p) return 0;
  if (scenario == NESTED || scenario == EARLY) {
    int top = lua_gettop(L);
    assert(lua_load(L, reader, NULL, "=nested", "t") == LUA_ERRMEM);
    assert(lua_gettop(L) == top+1);
    assert(!strcmp(lua_tostring(L, -1), "not enough memory"));
    lua_pop(L, 1);
    return 73;
  }
  deny_growth(L);
  return 0;
}

static int probe(lua_State *L) {
  if (scenario == READ) {
    assert(lua_load(L, reader, NULL, "=read", "t") == LUA_ERRMEM);
    assert(lua_gettop(L) == 1);
    return 1;
  }
  assert(luaL_loadstring(L, "return 42") == LUA_OK);
  int result = lua_dump(L, writer, NULL, 0);
  assert((scenario == NESTED || scenario == EARLY) && result == 73);
  assert(lua_gettop(L) == 1 && lua_isfunction(L, 1));
  lua_pushinteger(L, result);
  return 1;
}

int main(void) {
  int late_oom = 0;
  for (int gen=0; gen<2; ++gen) {
    memset(&mem, 0, sizeof mem);
    lua_State *L = lua_newstate(tracked_alloc, &mem, 51);
    assert(L);
    lua_gc(L, gen ? LUA_GCGEN : LUA_GCINC);
    for (int i=0; i<125; ++i) {
      scenario = i % 5;
      hits = pieces = 0;
      lua_pushcfunction(L, probe);
      int status = lua_pcall(L, 0, 1, 0);
      assert(hits == 1 && mem.allocations >= mem.fail_at);
      /* Registration of the source string after an early refusal must
       * surface allocation failure. A refusal at final flush is final. */
      if (scenario == EARLY) { assert(status == LUA_ERRMEM); ++late_oom; }
      else assert(status == ((scenario == WRITE || scenario == END_WRITE)
                             ? LUA_ERRMEM : LUA_OK));
      assert(lua_gettop(L) == 1);
      if (scenario >= NESTED && status == LUA_OK) assert(lua_tointeger(L, 1) == 73);
      else assert(!strcmp(lua_tostring(L, 1), "not enough memory"));
      mem.fail_at = 0;
      lua_settop(L, 0);
      assert(luaL_dostring(L, "return 6*7") == LUA_OK && lua_tointeger(L, 1) == 42);
      lua_settop(L, 0);
      lua_gc(L, LUA_GCCOLLECT);
    }
    lua_close(L);
    assert(!mem.live && !mem.bytes);
  }
  printf("250 I/O recoveries OK, late OOM after early refusal %d/50\n", late_oom);
}

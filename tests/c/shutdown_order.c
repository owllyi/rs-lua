#include "alloc.h"
#include "lauxlib.h"
#include <stdio.h>

/* Check outside Lua too: a finalizer error can be demoted to a warning. */
static int count, warnings, events[5];

static void warning(void *ud, const char *msg, int more) {
  (void)ud;
  assert(msg);
  if (!more) ++warnings;
}

static int closing(lua_State *L) {
  assert(lua_gettop(L) == 1 && lua_istable(L, 1));
  assert(count == 0);
  events[count++] = 0;
  return 0;
}

static int finalize(lua_State *L) {
  int id = *(int *)lua_touserdata(L, 1);
  assert(count < 5);
  events[count++] = id;
  if (id == 3) {
    /* State destruction must not rearm the object or queue new objects. */
    assert(lua_getmetatable(L, 1));
    lua_setmetatable(L, 1);
    *(int *)lua_newuserdatauv(L, sizeof(int), 0) = 9;
    assert(lua_getmetatable(L, 1));
    lua_setmetatable(L, -2);
  }
  if (id == 2) return luaL_error(L, "shutdown test");
  return 0;
}

int main(void) {
  for (int i = 0; i < 256; ++i) {
    Ledger ledger = {0};
    count = warnings = 0;
    lua_State *L = lua_newstate(tracked_alloc, &ledger, 17);
    assert(L);
    lua_setwarnf(L, warning, NULL);
    lua_gc(L, i % 2 ? LUA_GCGEN : LUA_GCINC);
    lua_newtable(L);
    lua_pushcfunction(L, finalize);
    lua_setfield(L, 1, "__gc");
    for (int id = 1; id <= 3; ++id) {
      *(int *)lua_newuserdatauv(L, sizeof(int), 0) = id;
      lua_pushvalue(L, 1);
      lua_setmetatable(L, -2);
    }
    lua_newtable(L);
    lua_newtable(L);
    lua_pushcfunction(L, closing);
    lua_setfield(L, -2, "__close");
    lua_setmetatable(L, -2);
    lua_toclose(L, -1);
    lua_close(L);
    assert(count == 4 && warnings == 1);
    assert(events[0] == 0 && events[1] == 3 && events[2] == 2 && events[3] == 1);
    assert(!ledger.live && !ledger.bytes);
  }
  puts("256 states: close, reverse finalization, warning and zero allocator balance OK");
}

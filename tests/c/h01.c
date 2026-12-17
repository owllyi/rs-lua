#include "alloc.h"
#include <stdint.h>
#include <stdio.h>

int main(void) {
  Ledger l = {0};
  lua_State *L = lua_newstate(tracked_alloc, &l, 123u);
  assert(L && lua_gettop(L) == 0 && lua_version(L) == 505);
  void *ud = NULL;
  assert(lua_getallocf(L, &ud) == tracked_alloc && ud == &l);
  memset(lua_getextraspace(L), 0x55, LUA_EXTRASPACE);
  int ok = 0;
  lua_pushinteger(L, 42);
  assert(lua_tointegerx(L, -1, &ok) == 42 && ok && lua_gettop(L)==1);
  assert(lua_tointegerx(L, 1, NULL) == 42 && lua_isinteger(L, 1));
  assert(lua_type(L, 2) == LUA_TNONE);
  assert(lua_tointegerx(L, 2, &ok) == 0 && !ok);
  lua_pushinteger(L, INT64_MIN);
  lua_pushinteger(L, INT64_MAX);
  assert(lua_tointeger(L, -2) == INT64_MIN && lua_tointeger(L, -1) == INT64_MAX);
  lua_settop(L, -2);
  lua_settop(L, 3);
  assert(lua_type(L, -1) == LUA_TNIL);
  assert(*(unsigned char *)lua_getextraspace(L) == 0x55);
  lua_close(L);
  assert(l.live == 0 && l.bytes == 0);
  size_t normal = l.allocations;
  for (size_t i=1; i<=normal; ++i) {
    Ledger bad = {.fail_at = i};
    L = lua_newstate(tracked_alloc, &bad, 123u);
    if (L) { assert(i>2); lua_close(L); }
    assert(!bad.live && !bad.bytes);
  }
  puts("H01 state, allocator, integers, failure cleanup OK");
}

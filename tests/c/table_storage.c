/* Observable size and lifetime of tables requested through lua_Alloc.
 * The allocator forces every resize to move. Use independent states to
 * exclude stack growth and deferred garbage from the measured region. */
#include "alloc.h"
#include <stdio.h>

static void allocate(int narr, int nrec) {
  Ledger mem = {0};
  lua_State *L = lua_newstate(tracked_alloc, &mem, 123);
  assert(L);
  lua_gc(L, LUA_GCSTOP);
  size_t before = mem.bytes, live = mem.live;
  lua_createtable(L, narr, nrec);
  printf("%d %d %zu %zu\n", narr, nrec, mem.bytes-before, mem.live-live);
  assert(mem.live == live + 1 + (narr > 0) + (nrec > 0));
  /* Exercise probing, array spill, tombstones, and a moving resize. */
  for (int i = 1; i <= 96; ++i) {
    lua_pushinteger(L, -i);
    lua_rawseti(L, -2, -i*17);
    lua_pushinteger(L, i);
    lua_rawseti(L, -2, i);
  }
  for (int i = 1; i <= 96; i += 3) {
    lua_pushnil(L);
    lua_rawseti(L, -2, -i*17);
  }
  for (int i = 1; i <= 96; ++i) {
    assert(lua_rawgeti(L, -1, i) == LUA_TNUMBER && lua_tointeger(L, -1) == i);
    lua_pop(L, 1);
    int tag = lua_rawgeti(L, -1, -i*17);
    if (i%3 == 1) assert(tag == LUA_TNIL);
    else assert(tag == LUA_TNUMBER && lua_tointeger(L, -1) == -i);
    lua_pop(L, 1);
  }
  assert(lua_rawlen(L, -1) == 96);
  lua_close(L);
  assert(!mem.live && !mem.bytes);
}

int main(void) {
  const int arrays[] = {0, 1, 2, 7, 8, 63, 64, 255, 1025};
  const int records[] = {0, 1, 2, 3, 4, 5, 7, 8, 9, 16, 31, 128, 257};
  for (size_t i = 0; i < sizeof arrays / sizeof arrays[0]; ++i)
    for (size_t j = 0; j < sizeof records / sizeof records[0]; ++j)
      allocate(arrays[i], records[j]);
}

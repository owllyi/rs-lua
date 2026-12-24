/* Single-threaded standalone probe. Forward all requests unchanged. */
#include "lua.h"
#include <stdlib.h>
typedef struct {
  lua_Alloc prior;
  void *ud;
  lua_Integer create, resize, release, bytes;
} Counts;

static void *record(void *ud, void *p, size_t old, size_t size) {
  Counts *c = ud;
  if (size == 0) c->release++;
  else if (p) c->resize++;
  else c->create++;
  c->bytes += (lua_Integer)size;
  return c->prior(c->ud, p, old, size);
}

int count_alloc(lua_State *L) {
  Counts c = {0};
  c.prior = lua_getallocf(L, &c.ud);
  lua_setallocf(L, record, &c);
  int status = lua_pcall(L, 0, 0, 0);
  lua_setallocf(L, c.prior, c.ud);
  if (status != LUA_OK) return lua_error(L);
  lua_pushinteger(L, c.create);
  lua_pushinteger(L, c.resize);
  lua_pushinteger(L, c.release);
  lua_pushinteger(L, c.bytes);
  return 4;
}

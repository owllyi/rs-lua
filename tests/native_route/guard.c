/* Link only into the single-threaded route probe. No production hooks. */
#include "lua.h"
#include <stddef.h>

static size_t entries;
extern int __real_rs_invoke_c(lua_State *, lua_CFunction);
int __wrap_rs_invoke_c(lua_State *L, lua_CFunction f) {
  entries++;
  return __real_rs_invoke_c(L, f);
}

size_t guard_entries(void) { return entries; }

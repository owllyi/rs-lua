/* All Lua errors cross the Rust boundary as negative status codes. */
#include "lualib.h"

#define BASE_ENTRY(name, entry)                              \
  extern int rs_base_##name(lua_State *);                    \
  int entry(lua_State *L) {                                  \
    int count = rs_base_##name(L);                           \
    if (count < 0) raise_status(L, -count);                  \
    return count;                                            \
  }

#define BASE_FUNCTION(name) BASE_ENTRY(name, rs_wrap_base_##name)
BASE_ENTRY(open, luaopen_base)
BASE_FUNCTION(assert)
BASE_FUNCTION(collectgarbage)
BASE_FUNCTION(dofile)
BASE_FUNCTION(error)
BASE_FUNCTION(getmetatable)
BASE_FUNCTION(ipairs)
BASE_FUNCTION(ipairsaux)
BASE_FUNCTION(loadfile)
BASE_FUNCTION(load)
BASE_FUNCTION(next)
BASE_FUNCTION(pairs)
BASE_FUNCTION(pcall)
BASE_FUNCTION(print)
BASE_FUNCTION(rawequal)
BASE_FUNCTION(rawget)
BASE_FUNCTION(rawlen)
BASE_FUNCTION(rawset)
BASE_FUNCTION(select)
BASE_FUNCTION(setmetatable)
BASE_FUNCTION(tonumber)
BASE_FUNCTION(tostring)
BASE_FUNCTION(type)
BASE_FUNCTION(xpcall)
#undef BASE_FUNCTION
#undef BASE_ENTRY

extern int rs_base_warn(lua_State *);
int rs_wrap_base_warn(lua_State *L) {
  int count=rs_base_warn(L);
  if (count<0) raise_status(L,-count);
  for (int i=1; i<=count; ++i)
    lua_warning(L,lua_tostring(L,i),i<count);
  return 0;
}

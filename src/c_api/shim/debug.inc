/* The guarded addresses, not the Rust implementations, are registered as
 * public C functions. A Lua error only jumps after Rust has returned. */
#include "lauxlib.h"
#include "lualib.h"

#define DEBUG_ENTRY(name, entry)                            \
  extern int rs_db_##name(lua_State *);                     \
  int entry(lua_State *L) {                                 \
    int n = rs_db_##name(L);                                \
    if (n < 0) raise_status(L, -n);                        \
    return n;                                               \
  }
#define DEBUG_CALLBACK(name) DEBUG_ENTRY(name, rs_wrap_db_##name)
DEBUG_ENTRY(open, luaopen_debug)
DEBUG_CALLBACK(debug)
DEBUG_CALLBACK(getregistry)
DEBUG_CALLBACK(getmetatable)
DEBUG_CALLBACK(setmetatable)
DEBUG_CALLBACK(getuservalue)
DEBUG_CALLBACK(setuservalue)
DEBUG_CALLBACK(getinfo)
DEBUG_CALLBACK(getlocal)
DEBUG_CALLBACK(setlocal)
DEBUG_CALLBACK(getupvalue)
DEBUG_CALLBACK(setupvalue)
DEBUG_CALLBACK(upvalueid)
DEBUG_CALLBACK(upvaluejoin)
DEBUG_CALLBACK(gethook)
DEBUG_CALLBACK(sethook)
DEBUG_CALLBACK(traceback)
#undef DEBUG_CALLBACK
#undef DEBUG_ENTRY

extern int rs_db_hook(lua_State *, const lua_Debug *);
static void db_hook(lua_State *L, lua_Debug *ar) {
  CHECK(rs_db_hook(L, ar));
}
const lua_Hook rs_debug_hook = db_hook;

extern int rs_l_traceback(lua_State *, lua_State *, const char *, int);
void luaL_traceback(lua_State *L, lua_State *from, const char *msg, int level) {
  CHECK(rs_l_traceback(L, from, msg, level));
}

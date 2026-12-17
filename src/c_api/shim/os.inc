/* The Rust code has released its borrows and buffers before an error
 * jumps back to the enclosing C guard. */
#include "lauxlib.h"
#include "lualib.h"

static int os_count(lua_State *L, int count) {
  if (count < 0) raise_status(L, -count);
  return count;
}

extern int rs_os_fileresult(lua_State *, int, const char *);
extern int rs_os_execresult(lua_State *, int);

int luaL_fileresult(lua_State *L, int stat, const char *fname) {
  return os_count(L, rs_os_fileresult(L, stat, fname));
}
int luaL_execresult(lua_State *L, int stat) {
  return os_count(L, rs_os_execresult(L, stat));
}

#define OS_ENTRY(name, entry)                               \
  extern int rs_os_##name(lua_State *);                      \
  int entry(lua_State *L) {                                 \
    return os_count(L, rs_os_##name(L));                    \
  }
#define OS_FUNCTION(name) OS_ENTRY(name, rs_wrap_os_##name)
OS_ENTRY(open, luaopen_os)
OS_FUNCTION(clock)
OS_FUNCTION(date)
OS_FUNCTION(difftime)
OS_FUNCTION(execute)
OS_FUNCTION(exit)
OS_FUNCTION(getenv)
OS_FUNCTION(remove)
OS_FUNCTION(rename)
OS_FUNCTION(setlocale)
OS_FUNCTION(time)
OS_FUNCTION(tmpname)
#undef OS_FUNCTION
#undef OS_ENTRY

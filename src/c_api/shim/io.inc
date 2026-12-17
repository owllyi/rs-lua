/* Only this guard boundary can raise a nonlocal Lua error.  In particular,
 * a luaL_Stream.closef provided by an extension runs under rs_invoke_c. */
#include "lauxlib.h"
#include "lualib.h"

#define IO_ENTRY(name, entry)                              \
  extern int rs_io_##name(lua_State *);                    \
  int entry(lua_State *L) {                                \
    int count = rs_io_##name(L);                           \
    if (count < 0) raise_status(L, -count);                 \
    return count;                                          \
  }
#define IO_FUNCTION(name) IO_ENTRY(name, rs_wrap_io_##name)
IO_ENTRY(module, luaopen_io)
IO_FUNCTION(close)
IO_FUNCTION(flush)
IO_FUNCTION(input)
IO_FUNCTION(lines)
IO_FUNCTION(open)
IO_FUNCTION(output)
IO_FUNCTION(popen)
IO_FUNCTION(read)
IO_FUNCTION(tmpfile)
IO_FUNCTION(type)
IO_FUNCTION(write)
IO_FUNCTION(f_read)
IO_FUNCTION(f_write)
IO_FUNCTION(f_lines)
IO_FUNCTION(f_flush)
IO_FUNCTION(f_seek)
IO_FUNCTION(f_close)
IO_FUNCTION(f_setvbuf)
IO_FUNCTION(f_gc)
IO_FUNCTION(f_tostring)
IO_FUNCTION(readline)
IO_FUNCTION(fclose)
IO_FUNCTION(pclose)
IO_FUNCTION(noclose)
#undef IO_FUNCTION
#undef IO_ENTRY

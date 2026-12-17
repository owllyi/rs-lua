/* Linux test host only. Keep the real child and wait status. Isolate
 * residual errno after successful waits from Lua's status decoding. */
#include <errno.h>
#include <stdio.h>
#include <stdlib.h>
#include <sys/wait.h>
#include "lua.h"
#include "lauxlib.h"
#include "lualib.h"

int __real_system(const char *);
static int calls, residual;

int __wrap_system(const char *cmd) {
  errno = 0;
  int status = __real_system(cmd);
  int saved = errno;
  if (cmd && status != -1) {
    ++calls;
    if (saved && status) ++residual;
    printf("wait=%d errno=%d\n", status, saved);
    errno = 0;
  } else errno = saved;
  return status;
}

int main(void) {
  lua_State *L = luaL_newstate();
  if (!L) return 1;
  luaL_openlibs(L);
  if (luaL_dofile(L, "process.lua")) {
    fprintf(stderr, "%s\n", lua_tostring(L, -1));
    lua_close(L);
    return 1;
  }
  lua_close(L);
  printf("commands=%d nonzero_with_errno=%d\n", calls, residual);
  return calls != 10;
}

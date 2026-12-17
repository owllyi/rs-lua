/* Benchmark the same CLI-independent Lua chunk at an explicit hash seed.
 * The harness passes the source on stdin and grants only the resources
 * allowed by tests/thirdparty/runner.py in the launching process. */
#include <errno.h>
#include <limits.h>
#include <stdio.h>
#include <stdlib.h>
#include "lua.h"
#include "lauxlib.h"
#include "lualib.h"

static void *allocate(void *ud, void *p, size_t before, size_t after) {
  (void)ud;
  (void)before;
  if (!after) {
    free(p);
    return NULL;
  }
  return realloc(p, after);
}

int main(int argc, char **argv) {
  if (argc != 2 || argv[1][0] < '0' || argv[1][0] > '9') return 2;
  char *end;
  errno = 0;
  unsigned long seed = strtoul(argv[1], &end, 10);
  if (errno || *end || seed > UINT_MAX) return 2;

  lua_State *L = lua_newstate(allocate, NULL, (unsigned)seed);
  if (!L) return 1;
  luaL_openlibs(L);
  int status = luaL_loadfilex(L, NULL, "t");
  if (status == LUA_OK) status = lua_pcall(L, 0, 0, 0);
  if (status != LUA_OK) {
    const char *message = lua_tostring(L, -1);
    fprintf(stderr, "%s\n", message ? message : "benchmark failed");
  }
  lua_close(L);
  return status != LUA_OK;
}

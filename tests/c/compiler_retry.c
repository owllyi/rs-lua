/* Failure at every allocation of a syntax diagnostic, string.dump or a
 * fresh binary load. Compare each engine to its own normal request stream:
 * implementation-specific scratch allocations need not have the same count. */
#include "emergency_track.h"
#include "lauxlib.h"
#include "lualib.h"
#include <stdio.h>

#define RUN64 "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef"
#define RUN256 RUN64 RUN64 RUN64 RUN64
#define TEXT RUN256 RUN256 RUN256 RUN256 RUN256
#define NAME "@compiler-retry-probe-with-a-shared-debug-source-name.lua"
static const char program[] =
  "local x=39;local a='" TEXT "';"
  "return function(y) return x+y,a,'" TEXT "' end";
static const char invalid[] =
  "local p='shared';local function f(a) return a,p end; "
  "local r=f(p);return r+";
typedef enum { BAD, DUMP, STRIP, RELOAD } Path;

static int external_attempts;

static int encode(lua_State *L, int strip) {
  lua_pushvalue(L, 1);
  lua_pushvalue(L, 2);
  lua_pushboolean(L, strip);
  return lua_pcall(L, 2, 1, 0);
}

static int operation(lua_State *L, Path path) {
  if (path == BAD)
    return luaL_loadbufferx(L, invalid, sizeof invalid - 1, NAME, "t");
  if (path != RELOAD) return encode(L, path == STRIP);
  size_t size;
  const char *bytes = lua_tolstring(L, 3, &size);
  assert(bytes && size > 1024);
  return luaL_loadbufferx(L, bytes, size, NAME, "b");
}

static void check(lua_State *L, int i) {
  lua_pushvalue(L, i);
  assert(lua_pcall(L, 0, 1, 0) == LUA_OK);
  lua_pushinteger(L, 3);
  assert(lua_pcall(L, 1, 3, 0) == LUA_OK);
  assert(lua_tointeger(L, -3) == 42 && lua_rawlen(L, -2) == sizeof TEXT - 1);
  assert(lua_tostring(L, -2) == lua_tostring(L, -1));
  assert(!memcmp(lua_tostring(L, -1), TEXT, sizeof TEXT));
  lua_pop(L, 3);
}

static size_t trial(Path path, int mode, size_t at, int budget, size_t required) {
  Fault f = {0};
  lua_State *L = lua_newstate(fault_alloc, &f, 191);
  assert(L);
  luaL_requiref(L, LUA_STRLIBNAME, luaopen_string, 0);
  lua_getfield(L, -1, "dump");
  lua_remove(L, 1);
  assert(luaL_loadbufferx(L, program, sizeof program - 1, NAME, "t") == LUA_OK);
  if (path == RELOAD) assert(encode(L, 0) == LUA_OK);
  int top = lua_gettop(L);
  lua_gc(L, mode);
  lua_gc(L, LUA_GCCOLLECT);
  lua_gc(L, LUA_GCSTOP);
  arm(L, &f, at, budget);
  int status = operation(L, path);
  f.active = 0;
  int expected = path == BAD ? LUA_ERRSYNTAX : LUA_OK;
  /* luaL_Buffer grows and shrinks its external block by calling the
   * host allocator directly. These requests never enter GC retry. */
  const int dumping = path == DUMP || path == STRIP;
  const size_t cap = LUAL_BUFFERSIZE + LUAL_BUFFERSIZE / 2;
  const int raw = dumping && ((!f.req.old && f.req.size == cap) ||
                              (f.req.old == cap && f.req.size > LUAL_BUFFERSIZE));
  /* With collection stopped, only the generational run requests extra
   * frame/stack space during the explicit step after closing the box.
   * The complete output must survive rejection of these late requests. */
  const int late = dumping && mode == LUA_GCGEN && at > required;
  const int want = !late && (raw || budget == 2) ? LUA_ERRMEM : expected;
  if (raw && budget == 1) ++external_attempts;
  const int once = f.req.denied == 1 && !f.req.retries;
  const int observed = raw ? once : !budget || observed_retry(&f) || (late && once);
  if (status != want || !observed) {
    fprintf(stderr, "path=%d gc=%d request=%zu denied=%d/%d size=%zu status=%d retries=%d\n",
            path, mode, at, f.req.denied, budget, f.req.size, status, f.req.retries);
    abort();
  }
  assert(lua_gettop(L) == top + 1 && !lua_gc(L, LUA_GCISRUNNING));
  if (status == LUA_ERRMEM) {
    assert(!strcmp(lua_tostring(L, -1), "not enough memory"));
    lua_pop(L, 1);
    assert(operation(L, path) == expected);
  }
  if (path == BAD) {
    assert(strstr(lua_tostring(L, -1), "near <eof>"));
  } else {
    if (path != RELOAD) {
      size_t size;
      const char *bytes = lua_tolstring(L, -1, &size);
      assert(bytes && size > 1024);
      assert(luaL_loadbufferx(L, bytes, size, NAME, "b") == LUA_OK);
    }
    lua_gc(L, LUA_GCCOLLECT);
    check(L, -1);
  }
  lua_settop(L, 2);
  lua_gc(L, LUA_GCCOLLECT);
  check(L, 2);
  assert(f.discarded == 1 && lua_gettop(L) == 2);
  lua_close(L);
  assert(f.discarded == 1 && !f.ledger.live && !f.ledger.bytes);
  return f.req.requests;
}

int main(void) {
  size_t total = 0, required[RELOAD + 1] = {0};
  for (int mode = 0; mode < 2; ++mode) {
    for (Path p = BAD; p <= RELOAD; ++p) {
      int gc = mode ? LUA_GCGEN : LUA_GCINC;
      size_t n = trial(p, gc, 0, 0, 0);
      if (!mode) required[p] = n;
      if (p == DUMP || p == STRIP) assert(n == required[p] + 2u * mode);
      assert(n > 0 && n <= 512);
      external_attempts = 0;
      for (size_t at = 1; at <= n; ++at) {
        trial(p, gc, at, 1, required[p]);
        trial(p, gc, at, 2, required[p]);
      }
      assert(external_attempts == (p == DUMP || p == STRIP ? 2 : 0));
      total += 2 * n + 1;
    }
  }
  printf("compiler diagnostics, dump, strip and reload: %zu retry trials OK\n", total);
}

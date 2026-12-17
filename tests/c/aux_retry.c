/* Single and persistent allocator refusals through auxiliary C entry points.
 * The raw backing-store resize is intentionally not a GC-retried request. */
#include "emergency_track.h"
#include "lauxlib.h"
#include <stdarg.h>
#include <stdio.h>

typedef enum {
  INLINE, BOX, HEADER, RAW, FORMAT, VFORMAT, EXPLICIT, CONVERT,
  METAFIELD, TRACE, REFERENCE, REGISTER, VERSION
} Op;
static const char *const label[] = {
  "inline", "box", "header", "raw", "format", "vformat", "error",
  "convert", "metafield", "trace", "ref", "register", "version"
};
typedef struct {
  Fault fault;
  Op op;
  int budget;
} Scenario;

enum { BIG = 2 * LUAL_BUFFERSIZE + 43 };
static const char key[] = "metatable name deliberately exceeding the short string threshold";
static const char message[] = "format:827364";
static const char memerr[] = "not enough memory";

static void start(lua_State *L, Scenario *s) {
  if (s->budget) arm(L, &s->fault, 1, s->budget);
}
static const char *vf(lua_State *L, const char *fmt, ...) {
  va_list ap;
  va_start(ap, fmt);
  const char *v = lua_pushvfstring(L, fmt, ap);
  va_end(ap);
  return v;
}

static int invoke(lua_State *L) {
  void *ud;
  assert(lua_getallocf(L, &ud) == fault_alloc);
  Scenario *s = ud;
  luaL_Buffer b;
  switch (s->op) {
    case INLINE:
      luaL_buffinit(L, &b);
      luaL_addstring(&b, key);
      start(L, s);
      luaL_pushresult(&b);
      break;
    case BOX:
      luaL_buffinit(L, &b);
      memset(luaL_prepbuffer(&b), 'b', LUAL_BUFFERSIZE);
      luaL_addsize(&b, LUAL_BUFFERSIZE);
      lua_pushliteral(L, "-tail");
      start(L, s);
      luaL_addvalue(&b);  /* box promotion while a value is above it */
      luaL_pushresult(&b);
      break;
    case RAW:
      luaL_buffinitsize(L, &b, BIG);
      start(L, s);
      luaL_prepbuffsize(&b, BIG * 2);
      luaL_addstring(&b, "done");
      luaL_pushresult(&b);
      break;
    case HEADER:
      memset(luaL_buffinitsize(L, &b, BIG), 'z', BIG);
      assert(b.size == BIG + 1);  /* skip the final raw resize */
      start(L, s);
      luaL_pushresultsize(&b, BIG);
      break;
    case FORMAT:
      start(L, s);
      lua_pushfstring(L, "format:%I", (lua_Integer)827364);
      break;
    case VFORMAT:
      start(L, s);
      if (!vf(L, "format:%I", (lua_Integer)827364)) {
        assert(lua_gettop(L) == 0); /* Lua 5.5's non-throwing formatter */
        lua_pushnil(L);
      }
      break;
    case EXPLICIT:
      start(L, s);
      return luaL_error(L, "format:%I", (lua_Integer)827364);
    case CONVERT:
      lua_pushinteger(L, 827364);
      start(L, s);
      luaL_tolstring(L, 1, NULL);
      assert(lua_isinteger(L, 1));
      break;
    case METAFIELD:
      lua_newtable(L);
      lua_newtable(L);
      lua_setmetatable(L, 1);
      start(L, s);
      assert(luaL_getmetafield(L, 1, key) == LUA_TNIL && lua_gettop(L) == 1);
      break;
    case TRACE:
      start(L, s);
      luaL_traceback(L, L, "probe", 0);
      break;
    case REFERENCE: {
      lua_newtable(L);
      lua_pushinteger(L, 827364);
      start(L, s);
      int ref = luaL_ref(L, 1);
      assert(ref >= 0 && lua_rawgeti(L, 1, ref) == LUA_TNUMBER);
      luaL_unref(L, 1, ref);
      break;
    }
    case REGISTER:
      start(L, s);
      luaL_newmetatable(L, key);
      break;
    case VERSION:
      start(L, s);
      luaL_checkversion_(L, 504, LUAL_NUMSIZES);
      assert(0);
  }
  return 1;
}

static int string_is(lua_State *L, const char *s) {
  return lua_type(L, -1) == LUA_TSTRING && !strcmp(lua_tostring(L, -1), s);
}
static int valid(lua_State *L, int rc, Op op, int fail) {
  if (fail) {
    if (op == VFORMAT) return rc == LUA_OK && lua_isnil(L, -1);
    return rc == LUA_ERRMEM && string_is(L, memerr);
  }
  if (op == EXPLICIT) return rc == LUA_ERRRUN && string_is(L, message);
  if (op == VERSION)
    return rc == LUA_ERRRUN && string_is(L, "version mismatch: app. needs 504.0, Lua core provides 505.0");
  if (rc) return 0;
  switch (op) {
    case INLINE: return string_is(L, key);
    case BOX:
      return lua_rawlen(L, -1) == LUAL_BUFFERSIZE + 5
        && !strcmp(lua_tostring(L, -1) + LUAL_BUFFERSIZE, "-tail");
    case HEADER:
      return lua_rawlen(L, -1) == BIG && lua_tostring(L, -1)[BIG - 1] == 'z';
    case RAW: return string_is(L, "done");
    case FORMAT: case VFORMAT: return string_is(L, message);
    case CONVERT: return string_is(L, "827364");
    case METAFIELD: case REGISTER: return lua_istable(L, -1);
    case TRACE: return lua_isstring(L, -1) && strstr(lua_tostring(L, -1), "probe\nstack traceback:");
    case REFERENCE: return lua_tointeger(L, -1) == 827364;
    default: return 0;
  }
}

static int scenario(Op op, int budget) {
  Scenario s = {.op = op, .budget = budget};
  lua_State *L = lua_newstate(fault_alloc, &s, 17);
  assert(L);
  lua_gc(L, LUA_GCSTOP);
  lua_gc(L, LUA_GCCOLLECT);
  assert(lua_checkstack(L, 64));
  lua_pushcfunction(L, invoke);
  int rc = lua_pcall(L, 0, 1, 0);
  s.fault.active = 0;
  assert(lua_gettop(L) == 1);
  int retried = op == RAW ? s.fault.req.denied == 1 && !s.fault.req.retries
                          : observed_retry(&s.fault);
  int result = valid(L, rc, op, op == RAW || budget == 2);
  if (!result || !retried)
    fprintf(stderr, "%s/%d status=%d result=%d denied=%d retries=%d swept=%d old=%zu size=%zu\n",
            label[op], budget, rc, result, s.fault.req.denied, s.fault.req.retries,
            s.fault.discarded, s.fault.req.old, s.fault.req.size);
  lua_settop(L, 0);
  lua_gc(L, LUA_GCCOLLECT);
  assert(s.fault.discarded == 1);
  s.budget = 0;
  lua_pushcfunction(L, invoke);
  rc = lua_pcall(L, 0, 1, 0);
  assert(lua_gettop(L) == 1 && valid(L, rc, op, 0));
  lua_close(L);
  assert(!s.fault.ledger.live && !s.fault.ledger.bytes);
  return result && retried;
}

int main(int argc, char **argv) {
  int failures = 0;
  int pick[VERSION + 1] = {0};
  for (int i = 1; i < argc; ++i) {
    Op op = INLINE;
    while (op <= VERSION && strcmp(argv[i], label[op])) ++op;
    if (op > VERSION || pick[op]) {
      fprintf(stderr, "unknown or duplicate case %s\n", argv[i]);
      return 2;
    }
    pick[op] = 1;
  }
  for (Op op = INLINE; op <= VERSION; ++op) {
    if (argc > 1 && !pick[op]) continue;
    for (int n = 1; n <= 2; ++n)
      if (!scenario(op, n)) ++failures;
  }
  if (failures) return 1;
  puts("auxiliary allocator retries, status and recovery OK");
}

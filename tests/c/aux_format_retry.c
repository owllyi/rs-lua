/* Probe all temporary and final string allocations separately. Each library
 * calibrates its own request count before fault injection. */
#include "emergency_track.h"
#include "lauxlib.h"
#include <stdarg.h>
#include <stdio.h>

typedef enum { PUSH, VARGS, ERROR_MSG, METHOD, TRACE, NIL, FALSE_VAL, TRUE_VAL, SIZE } Op;
enum { SPACE = LUA_IDSIZE + LUA_N2SBUFFSZ + 95 };
typedef struct {
  Fault fault;
  Op op;
  size_t at;
  int budget, calls, released;
  char input[SPACE + 1];
} Probe;

static Probe *probe(lua_State *L) {
  void *p;
  assert(lua_getallocf(L, &p) == fault_alloc);
  return p;
}

static void *release(void *ud, void *ptr, size_t old, size_t n) {
  Probe *p = ud;
  assert(ptr == p->input && old == sizeof p->input && n == 0);
  ++p->released;
  return NULL;
}

static const char *vf(lua_State *L, const char *fmt, ...) {
  va_list ap;
  va_start(ap, fmt);
  const char *result = lua_pushvfstring(L, fmt, ap);
  va_end(ap);
  return result;
}

static int format(lua_State *L, Probe *p) {
  /* Fill the inline buffer exactly. Every following fragment moves the
   * allocation. Both the format and a later %s argument are Lua stack roots. */
  const char *arg = lua_pushexternalstring(L, p->input, SPACE, release, p);
  const char *fmt = lua_pushliteral(L, "%s:%d%I%f%U%p%c%%%s%s.tail");
  arm(L, &p->fault, p->at, p->budget);
#define ARGS arg, 321, (lua_Integer)LUA_MININTEGER, 7.5, 0x1f600UL, (void *)p, 0, arg, arg
  if (p->op == ERROR_MSG) return luaL_error(L, fmt, ARGS);
  const char *v = p->op == PUSH ? lua_pushfstring(L, fmt, ARGS) : vf(L, fmt, ARGS);
#undef ARGS
  p->fault.active = 0;
  assert(lua_tostring(L, 1) == arg && lua_tostring(L, 2) == fmt);
  if (v) {
    assert(lua_gettop(L) == 3 && v == lua_tostring(L, -1));
  } else {
    assert(p->op == VARGS && lua_gettop(L) == 2);
    lua_pushnil(L);
  }
  return 1;
}

static int method(lua_State *L) {
  Probe *p = probe(L);
  ++p->calls;
  assert(lua_istable(L, 1) && lua_checkstack(L, 1024));
  if (p->op == TRACE) {
    assert(!strcmp(lua_tostring(L, 2), LUA_LOADED_TABLE));
    lua_pushvalue(L, lua_upvalueindex(1));
  } else lua_pushinteger(L, 827364);
  /* Fail after stack relocation. Neither callback may be replayed. */
  arm(L, &p->fault, p->at, p->budget);
  return 1;
}

static int invoke(lua_State *L) {
  Probe *p = probe(L);
  if (p->op <= ERROR_MSG) return format(L, p);
  if (p->op == TRACE) {
    lua_newtable(L);
    lua_newtable(L);
    lua_pushcfunction(L, invoke);
    lua_setfield(L, -2, "probe");
    lua_pushcclosure(L, method, 1);
    lua_setfield(L, -2, "__index");
    lua_setmetatable(L, LUA_REGISTRYINDEX);
    luaL_traceback(L, L, "checking", 0);
    p->fault.active = 0;
    return 1;
  }
  if (p->op == METHOD) {
    lua_newtable(L);
    lua_newtable(L);
    lua_pushcfunction(L, method);
    lua_setfield(L, -2, "__tostring");
    lua_setmetatable(L, 1);
  } else {
    if (p->op == NIL) lua_pushnil(L);
    else if (p->op != SIZE) lua_pushboolean(L, p->op == TRUE_VAL);
    arm(L, &p->fault, p->at, p->budget);
    if (p->op == SIZE) {
      luaL_checkversion_(L, LUA_VERSION_NUM, LUAL_NUMSIZES + 1);
      abort();
    }
  }
  int type = lua_type(L, 1);
  size_t len;
  const char *result = luaL_tolstring(L, -1, &len);
  p->fault.active = 0;
  assert(lua_gettop(L) == 2 && lua_type(L, 1) == type);
  assert(result == lua_tostring(L, -1) && len == lua_rawlen(L, -1));
  return 1;
}

static void check(lua_State *L, Probe *p, int rc) {
  assert(lua_gettop(L) == 1 && !lua_gc(L, LUA_GCISRUNNING));
  if (p->budget == 2) {
    if (p->op == VARGS) assert(rc == LUA_OK && lua_isnil(L, -1));
    else assert(rc == LUA_ERRMEM && !strcmp(lua_tostring(L, -1), "not enough memory"));
    return;
  }
  assert(rc == (p->op == ERROR_MSG || p->op == SIZE ? LUA_ERRRUN : LUA_OK));
  assert(lua_type(L, -1) == LUA_TSTRING);
  size_t n;
  const char *s = lua_tolstring(L, -1, &n);
  if (p->op <= ERROR_MSG) {
    char want[3 * SPACE + 128];
    int len = snprintf(want, sizeof want, "%s:321%lld7.5\xf0\x9f\x98\x80%p%c%%%s%s.tail",
        p->input, (long long)LUA_MININTEGER, (void *)p, 0, p->input, p->input);
    assert(len > 0 && (size_t)len < sizeof want && n == (size_t)len);
    assert(!memcmp(s, want, n + 1));
  } else {
    static const char *const expected[] = {
      "827364", "checking\nstack traceback:\n\t[C]: in function 'probe'",
      "nil", "false", "true", "core and library have incompatible numeric types"
    };
    assert(!strcmp(s, expected[p->op - METHOD]));
  }
}

static size_t run(int mode, Op op, size_t at, int budget) {
  Probe p = {.op = op, .at = at, .budget = budget};
  memset(p.input, 'x', SPACE);
  lua_State *L = lua_newstate(fault_alloc, &p, 91);
  assert(L && !lua_gc(L, LUA_GCSTOP));
  if (mode == LUA_GCGEN) assert(lua_gc(L, mode) == LUA_GCINC);
  else assert(!lua_gc(L, LUA_GCCOLLECT));
  size_t count = 0;
  for (int pass = 0; pass < 2; ++pass) {
    lua_pushcfunction(L, invoke);
    int rc = lua_pcall(L, 0, 1, 0);
    p.fault.active = 0;
    Request *r = &p.fault.req;
    if (!pass) {
      count = r->requests;
      if (budget) {
        if (!observed_retry(&p.fault))
          fprintf(stderr, "op=%d mode=%d at=%zu budget=%d status=%d denied=%d retries=%d\n",
                  op, mode, at, budget, rc, r->denied, r->retries);
        assert(observed_retry(&p.fault));
        if (op <= VARGS && at == 1) assert(!r->old && r->size == SPACE + 1);
        if (op <= VARGS && at == 2) assert(r->old == SPACE + 1 && r->size == SPACE + 4);
      } else if (op <= VARGS) assert(r->reallocs >= 4);
    }
    assert(p.calls == (op == METHOD || op == TRACE ? pass + 1 : 0));
    assert(p.released == (op <= ERROR_MSG ? pass : 0));
    check(L, &p, rc);
    lua_pop(L, 1);
    assert(!lua_gc(L, LUA_GCCOLLECT));
    assert(p.fault.discarded == pass + 1);
    assert(p.released == (op <= ERROR_MSG ? pass + 1 : 0));
    p.at = p.budget = 0;  /* repeat without faults in the same state */
  }
  assert(lua_gc(L, mode) == mode);
  lua_close(L);
  assert(!p.fault.ledger.live && !p.fault.ledger.bytes);
  return count;
}

int main(void) {
  const int modes[] = {LUA_GCINC, LUA_GCGEN};
  for (size_t i = 0; i < sizeof modes / sizeof *modes; ++i) {
    for (Op op = PUSH; op <= SIZE; ++op) {
      size_t count = run(modes[i], op, 0, 0);
      /* Reserved words can already be interned. */
      assert(count <= 32 && (count || (op >= NIL && op <= TRUE_VAL)));
      for (size_t at = 1; at <= count; ++at) {
        run(modes[i], op, at, 1);
        /* luaL_error builds a separate location and concatenates in C Lua.
         * Only the initial allocation is common to both throwing paths. */
        if ((op != ERROR_MSG && op != SIZE) || at == 1)
          run(modes[i], op, at, 2);
      }
    }
  }
  puts("auxiliary formatting retries, buffer moves and metamethods OK");
}

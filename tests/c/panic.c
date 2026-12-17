#include "alloc.h"
#include "lauxlib.h"
#include <setjmp.h>
#include <stdio.h>

#if LUA_VERSION_RELEASE_NUM != 50501 || defined(NDEBUG)
#error "This host requires Lua 5.5.1 and active assertions"
#endif

/* Each case owns a fresh main state. Both ends of the escape are C frames.
 * The callbacks record all observations in static storage. No automatic
 * object changed after setjmp is read on the longjmp path. */
enum Case { DIRECT, NIL, MEMTEXT, OOM, CALL, CLOSE, REPLACE, CLOSEMEM, SWITCH };
static const struct {
  enum Case kind;
  const char *name;
  int status;
  const char *events;
} cases[] = {
  {DIRECT, "direct", LUA_ERRRUN, "Px"},
  {NIL, "nil", LUA_ERRRUN, "Pn"},
  {MEMTEXT, "memory-string", LUA_ERRMEM, "Pm"},
  {OOM, "allocation", LUA_ERRMEM, "Pm"},
  {CALL, "call", LUA_ERRRUN, "Px"},
  {CLOSE, "close", LUA_ERRRUN, "2x1xPx"},
  {REPLACE, "replace", LUA_ERRRUN, "2x1yPz"},
  {CLOSEMEM, "close-memory", LUA_ERRMEM, "2x1mPm"},
  {SWITCH, "switch", LUA_ERRRUN, "2x1xQx"},
};
static jmp_buf escape;
static Ledger ledger;
static int x, y, z;
static enum Case current;
static int status, top;
static char events[24];
static size_t used;

static char tag(lua_State *L, int index) {
  if (lua_type(L, index) == LUA_TLIGHTUSERDATA) {
    void *p = lua_touserdata(L, index);
    return p == &x ? 'x' : p == &y ? 'y' : p == &z ? 'z' : '?';
  }
  if (lua_type(L, index) == LUA_TSTRING) {
    const char *s = lua_tostring(L, index);
    if (!strcmp(s, "<no error object>")) return 'n';
    if (!strcmp(s, "not enough memory")) return 'm';
  }
  return '?';
}

static void record(char who, char what) {
  assert(used + 2 < sizeof events);
  events[used++] = who;
  events[used++] = what;
  events[used] = 0;
}

static int catch_error(lua_State *L, char who) {
  status = lua_status(L);
  top = lua_gettop(L);
  record(who, top ? tag(L, -1) : '?');
  longjmp(escape, 1);
}

static int first(lua_State *L) { return catch_error(L, 'P'); }
static int second(lua_State *L) { return catch_error(L, 'Q'); }

static int closer(lua_State *L) {
  int id = (int)lua_tointeger(L, lua_upvalueindex(1));
  /* Distinguish a late close during lua_close from proper error unwind. */
  if (lua_gettop(L) != 2 || lua_status(L) != LUA_OK) {
    record((char)('0' + id), '?');
    return 0;
  }
  assert(lua_checkstack(L, 1024));
  record((char)('0' + id), tag(L, 2));
  if (current == REPLACE) {
    lua_pushlightuserdata(L, id == 2 ? &y : &z);
    return lua_error(L);
  }
  if (current == CLOSEMEM && id == 2) {
    lua_pushliteral(L, "not enough memory");
    return lua_error(L);
  }
  if (current == SWITCH && id == 2)
    assert(lua_atpanic(L, second) == first);
  return 0;
}

static void mark(lua_State *L, int id) {
  lua_newtable(L);
  lua_newtable(L);
  lua_pushinteger(L, id);
  lua_pushcclosure(L, closer, 1);
  lua_setfield(L, -2, "__close");
  lua_setmetatable(L, -2);
  lua_toclose(L, -1);
}

static int inner(lua_State *L) {
  lua_pushlightuserdata(L, &x);
  return lua_error(L);
}

static void trigger(lua_State *L) {
  lua_pushinteger(L, 77); /* reset must discard unrelated values */
  switch (current) {
    case CALL:
      lua_pushcfunction(L, inner);
      lua_call(L, 0, 0);
      return;
    case OOM:
      ledger.fail_at = ledger.allocations + 1;
      lua_newtable(L);
      return;
    case NIL: lua_pushnil(L); break;
    case MEMTEXT: lua_pushliteral(L, "not enough memory"); break;
    default:
      if (current != DIRECT) {
        mark(L, 1);
        mark(L, 2);
      }
      lua_pushlightuserdata(L, &x);
  }
  lua_error(L);
}

static int run(size_t i) {
  memset(&ledger, 0, sizeof ledger);
  lua_State *L = lua_newstate(tracked_alloc, &ledger, 1);
  assert(L && !lua_atpanic(L, first));
  current = cases[i].kind;
  used = 0;
  status = top = -1;
  events[0] = 0;
  if (setjmp(escape) == 0) trigger(L);
  ledger.fail_at = 0;
  lua_close(L);
  assert(!ledger.live && !ledger.bytes);
  if (status != cases[i].status || top != 1 || strcmp(events, cases[i].events)) {
    fprintf(stderr, "%s: status=%d top=%d events=%s\n", cases[i].name, status, top, events);
    return 1;
  }
  return 0;
}

int main(void) {
  int failed = 0;
  for (size_t i = 0; i < sizeof cases / sizeof cases[0]; ++i)
    failed |= run(i);
  if (!failed) puts("panic: status, one error slot, close order, replacement and allocation OK");
  return failed;
}

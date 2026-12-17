/* Deny growth at entry or after a yield. Exercise every allocation prefix separately
 * because the collectors and their allocation schedules differ. */
#include "alloc.h"
#include "lauxlib.h"
#include "lualib.h"
#include <stdio.h>

static int closes, expected, pressure;
static int close_guard(lua_State *T) {
  assert(++closes == 1);
  if (expected == LUA_ERRMEM)
    assert(lua_isstring(T, 2) && !strcmp(lua_tostring(T, 2), "not enough memory"));
  else
    assert(lua_gettop(T) == 1);
  if (pressure == 2 && expected == LUA_ERRMEM) {
    lua_createtable(T, 4096, 0);
    abort(); /* Closing must also be protected when allocation fails again. */
  }
  return 0;
}

static int suspend(lua_State *T) {
  return lua_yield(T, 0);
}

/* A failed first activation has no frame to unwind. Both the original
 * arguments and the attempted function are visible until explicit close. */
static void entry_oom(int mode, int cfunc, int nargs, int consume) {
  Ledger mem = {0};
  lua_State *L = lua_newstate(tracked_alloc, &mem, 82);
  assert(L);
  lua_gc(L, mode);
  lua_State *T = lua_newthread(L);
  if (cfunc) lua_pushcfunction(T, suspend);
  else assert(luaL_loadstring(T, "return ...") == LUA_OK);
  const void *func = lua_topointer(T, 1);
  for (int i = 1; i < nargs; ++i) lua_pushinteger(T, 42 + i);
  if (nargs) lua_newtable(T);
  const void *arg = nargs ? lua_topointer(T, -1) : NULL;
  int n = -1;
  mem.fail_at = mem.allocations + 1;
  assert(lua_resume(T, L, nargs, &n) == LUA_ERRMEM);
  assert(lua_status(T) == LUA_ERRMEM && n == nargs + 2 && lua_gettop(T) == n);
  assert(!strcmp(lua_tostring(T, -1), "not enough memory"));
  if (consume) lua_xmove(T, L, 1);
  mem.fail_at = 0;
  lua_gc(L, LUA_GCCOLLECT);
  assert(lua_gettop(T) == n - consume && lua_topointer(T, 1) == func);
  for (int i = 1; i < nargs; ++i) assert(lua_tointeger(T, i + 1) == 42 + i);
  if (nargs) assert(lua_topointer(T, nargs + 1) == arg);
  assert(lua_closethread(T, L) == LUA_ERRMEM);
  assert(lua_status(T) == LUA_OK && lua_gettop(T) == 1);
  assert(!strcmp(lua_tostring(T, -1), "not enough memory"));
  lua_pop(T, 1);
  assert(luaL_loadstring(T, "return 42") == LUA_OK);
  assert(lua_resume(T, L, 0, &n) == LUA_OK && n == 1 && lua_tointeger(T, -1) == 42);
  lua_close(L);
  assert(!mem.live && !mem.bytes);
}

enum failure {
  TABLE, USERDATA, STRING, CONCAT, CONVERT, THREAD, CLOSURE, RAISE, SAME, CASES
};
static enum failure action;

static int body(lua_State *T, int status, lua_KContext ctx) {
  (void)status;
  (void)ctx;
  static char bytes[400];
  void *ud;
  lua_getallocf(T, &ud);
  Ledger *mem = ud;
  if (action == CONCAT) {
    lua_pushlstring(T, bytes, 100);
    lua_pushlstring(T, bytes, 100);
  }
  if (action == CONVERT) lua_pushinteger(T, 5);
  if (action == RAISE || action == SAME) lua_pushliteral(T, "not enough memory");
  if (action == RAISE) return lua_error(T);
  mem->fail_at = mem->allocations + 1;
  switch (action) {
    case TABLE: case SAME: lua_createtable(T, 400, 0); break;
    case USERDATA: lua_newuserdatauv(T, 400, 1); break;
    case STRING: lua_pushlstring(T, bytes, sizeof bytes); break;
    case CONCAT: lua_concat(T, 2); break;
    case CONVERT: lua_tolstring(T, -1, NULL); break;
    case THREAD: lua_newthread(T); break;
    case CLOSURE: lua_pushcclosure(T, suspend, 1); break;
    default: abort();
  }
  abort();
}

static int direct(lua_State *T) { return body(T, LUA_OK, 0); }
static int later(lua_State *T) { return lua_yieldk(T, 0, 0, body); }

/* lua_error may explicitly raise the reserved message. The original
 * object also stays visible when it is a live operand during a real OOM. */
static void callback_oom(int mode, int nested, int yield) {
  Ledger mem = {0};
  lua_State *L = lua_newstate(tracked_alloc, &mem, 81);
  assert(L);
  lua_gc(L, mode);
  lua_State *T = lua_newthread(L);
  if (nested)
    assert(luaL_loadstring(T, "local f=...; local x=f(20,30); return x") == LUA_OK);
  lua_pushcfunction(T, yield ? later : direct);
  if (!nested) {
    lua_pushinteger(T, 20);
    lua_pushinteger(T, 30);
  }
  int n = -1;
  int rc = lua_resume(T, L, nested ? 1 : 2, &n);
  if (yield) {
    assert(rc == LUA_YIELD && n == 0);
    rc = lua_resume(T, L, 0, &n);
  }
  mem.fail_at = 0;
  int extra = action == CONCAT ? 2 : (action == CONVERT || action == SAME || action == RAISE);
  assert(rc == LUA_ERRMEM && n == 3 + extra && lua_gettop(T) == n);
  assert(lua_tointeger(T, 1) == 20 && lua_tointeger(T, 2) == 30);
  if (action == CONCAT) assert(lua_rawlen(T, 3) == 100 && lua_rawlen(T, 4) == 100);
  if (action == CONVERT) assert(lua_isinteger(T, 3) && lua_tointeger(T, 3) == 5);
  if (action == SAME || action == RAISE) assert(lua_rawequal(T, 3, 4));
  assert(!strcmp(lua_tostring(T, -1), "not enough memory"));
  lua_xmove(T, L, 1);
  lua_gc(L, LUA_GCCOLLECT);
  assert(lua_closethread(T, L) == LUA_ERRMEM && lua_gettop(T) == 1);
  lua_xmove(T, L, 1);
  assert(lua_rawequal(L, -2, -1));
  lua_close(L);
  assert(!mem.live && !mem.bytes);
}

/* Deny only the child's table header, including its emergency retry.
 * The caller can still allocate a source prefix when it raises the error
 * returned by coroutine.resume. Test this independently of object sizes. */
typedef struct {
  Ledger mem;
  int active, blocked;
} RefuseTable;

static void *refuse_table(void *p, void *block, size_t old, size_t size) {
  RefuseTable *b = p;
  if (b->active && !block && size && old == LUA_TTABLE) {
    b->blocked++;
    return NULL;
  }
  return tracked_alloc(&b->mem, block, old, size);
}

static void rethrow(int mode, int yield, int level) {
  RefuseTable b = {0};
  lua_State *L = lua_newstate(refuse_table, &b, 121);
  assert(L);
  luaL_openlibs(L);
  lua_gc(L, mode);
  const char *source =
    "local pause, level=... "
    "local co=coroutine.create(function() "
    "  if pause then coroutine.yield() end "
    "  return {42} "
    "end) "
    "if pause then assert(coroutine.resume(co)) end "
    "local ok,msg=coroutine.resume(co) "
    "if not ok then error(msg,level) end return msg[1]";
  assert(luaL_loadbufferx(L, source, strlen(source), "@memerr.lua", "t") == LUA_OK);
  lua_pushvalue(L, 1);
  lua_pushboolean(L, yield);
  lua_pushinteger(L, level);
  b.active = 1;
  int rc = lua_pcall(L, 2, 1, 0);
  b.active = 0;
  assert(b.blocked == 2 && rc == (level ? LUA_ERRRUN : LUA_ERRMEM));
  assert(lua_gettop(L) == 2 && lua_type(L, -1) == LUA_TSTRING);
  assert(!strcmp(lua_tostring(L, -1), level ?
                 "memerr.lua:1: not enough memory" : "not enough memory"));
  lua_pop(L, 1);
  lua_pushboolean(L, yield);
  lua_pushinteger(L, level);
  assert(lua_pcall(L, 2, 1, 0) == LUA_OK && lua_tointeger(L, -1) == 42);
  lua_close(L);
  assert(!b.mem.live && !b.mem.bytes);
}

static size_t trial(int mode, size_t deny, int *failed) {
  Ledger mem = {0};
  lua_State *L = lua_newstate(tracked_alloc, &mem, 88);
  assert(L);
  lua_gc(L, mode);
  lua_State *T = lua_newthread(L);
  assert(luaL_loadstring(T,
    "local g <close> = ...; pause(); local a = {}; "
    "for i=1,16 do a[i]={i,i+1} end; return a[16][2]") == LUA_OK);
  lua_pushcfunction(T, suspend);
  lua_setglobal(T, "pause");
  lua_newtable(T);
  lua_newtable(T);
  lua_pushcfunction(T, close_guard);
  lua_setfield(T, -2, "__close");
  lua_setmetatable(T, -2);
  int n = 0;
  closes = 0;
  expected = LUA_OK;
  assert(lua_resume(T, L, 1, &n) == LUA_YIELD && n == 0);
  assert(lua_checkstack(T, 1024));
  lua_gc(L, LUA_GCCOLLECT);
  size_t before = mem.allocations;
  if (deny) mem.fail_at = before + deny;
  int rc = lua_resume(T, L, 0, &n);
  if (!pressure) mem.fail_at = 0;
  size_t requests = mem.allocations - before;
  if (rc == LUA_ERRMEM) {
    assert(deny && !closes && lua_status(T) == LUA_ERRMEM);
    expected = rc;
    ++*failed;
  } else {
    assert(rc == LUA_OK && n == 1 && lua_tointeger(T, -1) == 17);
  }
  assert(lua_closethread(T, L) == rc && closes == 1);
  mem.fail_at = 0;
  assert(lua_status(T) == LUA_OK);
  assert(lua_gettop(T) == (rc == LUA_ERRMEM));
  if (rc == LUA_ERRMEM) assert(!strcmp(lua_tostring(T, -1), "not enough memory"));
  lua_settop(T, 0);
  assert(luaL_loadstring(T, "return 42") == LUA_OK);
  assert(lua_resume(T, L, 0, &n) == LUA_OK && n == 1 && lua_tointeger(T, -1) == 42);
  lua_close(L);
  assert(!mem.live && !mem.bytes);
  return requests;
}

int main(void) {
  int modes[] = {LUA_GCINC, LUA_GCGEN};
  int counts[] = {0, 1, 2, 3, LUA_MINSTACK - 1};
  for (int m = 0; m < 2; ++m)
    for (int c = 0; c < 2; ++c)
      for (int take = 0; take < 2; ++take)
        for (size_t i = 0; i < sizeof counts / sizeof counts[0]; ++i)
          entry_oom(modes[m], c, counts[i], take);
  puts("first activation failures OK");
  for (int m = 0; m < 2; ++m)
    for (int nested = 0; nested < 2; ++nested)
      for (int yield = 0; yield < 2; ++yield)
        for (action = TABLE; action < CASES; ++action)
          callback_oom(modes[m], nested, yield);
  puts("callback allocation failures and error slots OK");
  for (int m = 0; m < 2; ++m)
    for (int yield = 0; yield < 2; ++yield)
      for (int level = 0; level < 2; ++level)
        rethrow(modes[m], yield, level);
  puts("child allocation failure and parent rethrow levels OK");
  /* 0 restores growth before close, 1 keeps denying it, 2 also
   * forces a second allocation failure inside the close callback. */
  for (pressure = 0; pressure <= 2; ++pressure)
  for (int m=0; m<2; ++m) {
    int failed = 0;
    size_t n = trial(modes[m], 0, &failed);
    assert(n && n < 256);
    for (size_t i=1; i<=n; ++i) trial(modes[m], i, &failed);
    assert(failed);
    printf("pressure=%d %s %d failures in %zu prefixes OK\n", pressure, m ? "gen" : "inc", failed, n);
  }
}

/* A hook can inspect the frame it interrupts. Raising an error from the
 * hook must not re-enable events while the message handler is running. */
#include "alloc.h"
#include "lauxlib.h"
#include "lualib.h"
#include <stdio.h>

enum { C_CALL, C_RETURN, LUA_RETURN, TAIL, LINE, COUNT };
enum { MASK = LUA_MASKCALL | LUA_MASKRET | LUA_MASKLINE | LUA_MASKCOUNT };
static int mode, raised, handled, events, at_error;
static char marker;

static void load(lua_State *L, const char *source) {
  assert(luaL_loadbufferx(L, source, strlen(source), "=hook-error", "t") == LUA_OK);
}

static int echo(lua_State *L) { return lua_gettop(L); }

static lua_Debug info(lua_State *L, int d) {
  lua_Debug ar = {0};
  assert(lua_getstack(L, d, &ar) && lua_getinfo(L, "Snultr", &ar));
  return ar;
}

static int noop(lua_State *L) {
  lua_Debug ar = info(L, 0);
  assert(!ar.ftransfer && !ar.ntransfer);
  return 0;
}

static void frames(lua_State *L, int offset) {
  static const int counts[] = {3, 3, 2, 1, 0, 0};
  int top = lua_gettop(L);
  lua_Debug active = info(L, offset);
  assert(active.ntransfer == counts[mode]);
  assert((active.ftransfer > 0) == (counts[mode] > 0));
  assert(lua_checkstack(L, 8192));
  lua_gc(L, LUA_GCCOLLECT);
  assert(lua_getinfo(L, "r", &active) && active.ntransfer == counts[mode]);
  for (int d = 0; d < 12; ++d) {
    lua_Debug ar;
    if (!lua_getstack(L, d, &ar)) break;
    assert(lua_getinfo(L, "nSltrf", &ar));
    assert(lua_isfunction(L, -1));
    lua_pop(L, 1);
    if (d != offset) assert(!ar.ftransfer && !ar.ntransfer);
    printf(" %d %s %s/%s line%d t%d e%d r%d+%d\n", d, ar.what, ar.name ? ar.name : "-",
           ar.namewhat, ar.currentline, ar.istailcall, ar.extraargs, ar.ftransfer, ar.ntransfer);
  }
  assert(lua_gettop(L) == top);
}

static int handler(lua_State *L) {
  assert(++handled == 1 && lua_touserdata(L, 1) == &marker);
  lua_Debug ar = info(L, 0);
  assert(!strcmp(ar.namewhat, "hook") && ar.name && !strcmp(ar.name, "?"));
  frames(L, 1);
  lua_pushcfunction(L, noop);
  assert(lua_pcall(L, 0, 0, 0) == LUA_OK && events == at_error);
  lua_pushinteger(L, 99);
  return 1;
}

static void hook(lua_State *L, lua_Debug *ar) {
  ++events;
  if (raised) return;
  if (mode == COUNT) {
    if (ar->event != LUA_HOOKCOUNT) return;
  } else if (mode == LINE) {
    if (ar->event != LUA_HOOKLINE || ar->currentline != 2) return;
  } else if (mode == TAIL) {
    if (ar->event != LUA_HOOKTAILCALL) return;
  } else {
    if (ar->event != (mode == C_CALL ? LUA_HOOKCALL : LUA_HOOKRET)) return;
    assert(lua_getinfo(L, "fS", ar));
    int match = mode == LUA_RETURN ? !strcmp(ar->what, "Lua") :
                                      lua_tocfunction(L, -1) == echo;
    lua_pop(L, 1);
    if (!match) return;
  }
  raised = 1;
  at_error = events;
  frames(L, 0);
  lua_pushlightuserdata(L, &marker);
  lua_error(L);
}

static void native(lua_State *L, int protected_call) {
  lua_State *T = lua_newthread(L);
  raised = handled = events = at_error = 0;
  if (protected_call) lua_pushcfunction(T, handler);
  load(T, "local function f(x,...)\n local y=echo(x,...)\n return y,77\nend\n"
          "local function g(x,...) return f(x,...) end\nlocal y=g(1,2,3)\nreturn y");
  lua_sethook(T, hook, MASK, 1);
  printf("C %d %d\n", mode, protected_call);
  if (protected_call) {
    assert(lua_pcall(T, 0, LUA_MULTRET, 1) == LUA_ERRRUN);
    assert(raised && handled == 1 && lua_gettop(T) == 2 && lua_tointeger(T, -1) == 99);
    assert(events == at_error);
    lua_pushcfunction(T, noop);
    assert(lua_pcall(T, 0, 0, 0) == LUA_OK && events == at_error + 2);
  } else {
    int n = 0;
    assert(lua_resume(T, L, 0, &n) == LUA_ERRRUN);
    assert(raised && !handled && lua_touserdata(T, -1) == &marker);
    printf(" failed %d\n", n);
    frames(T, 0);
    assert(lua_closethread(T, L) == LUA_ERRRUN && lua_status(T) == LUA_OK);
    lua_settop(T, 0);
    lua_sethook(T, NULL, 0, 0);
    lua_sethook(T, hook, MASK, 1);
    assert(lua_gethook(T) == hook && lua_gethookmask(T) == MASK);
    lua_pushcfunction(T, noop);
    assert(lua_resume(T, L, 0, &n) == LUA_OK && n == 0);
    /* Reset discarded the old frame. The failed hook never returned to
     * restore the thread's permission to deliver subsequent events. */
    assert(events == at_error);
  }
  lua_pop(L, 1);
  lua_gc(L, LUA_GCCOLLECT);
}

static void lua_hook(lua_State *L) {
  lua_State *T = lua_newthread(L);
  load(T, "local m=...\n"
          "local function f(x,...) local y=echo(x,...);return y,77 end\n"
          "local function g(x,...) return f(x,...) end\n"
          "local function watch(e,l)\n"
          " local a=debug.getinfo(2,'f')\n"
          " if (m==0 and a.func==echo and e=='call') or (m==1 and a.func==echo and e=='return')"
          " or (m==2 and a.func==f and e=='return') or (m==3 and e=='tail call')"
          " or (m==4 and l==2) then\n"
          "   error('lua-fail',0)\n"
          " end\nend\n"
          "debug.sethook(watch,'crl')\nlocal x=g(7,21,22)\nreturn x");
  lua_pushinteger(T, mode);
  int n = 0;
  assert(lua_resume(T, L, 1, &n) == LUA_ERRRUN && n == 2);
  assert(!strcmp(lua_tostring(T, -1), "lua-fail"));
  lua_Debug first = info(T, 0), second = info(T, 1);
  assert(first.name && !strcmp(first.name, "error") && !strcmp(second.namewhat, "hook"));
  printf("Lua %d\n", mode);
  frames(T, 2);
  assert(lua_closethread(T, L) == LUA_ERRRUN);
  lua_pop(L, 1);
  lua_gc(L, LUA_GCCOLLECT);
}

static int protect, closed;
static int relay(lua_State *T) {
  if (protect) {
    assert(lua_pcall(T, 0, 1, 0) == LUA_ERRRUN && closed == 1);
  } else {
    lua_call(T, 0, 1);
    assert(0 && "lua_call should propagate the error");
  }
  return 1;
}

static int final(lua_State *T) {
  assert(!strcmp(lua_tostring(T, 2), "nested") && ++closed == 1);
  return 0;
}

static void nested(lua_State *L) {
  lua_State *T = lua_newthread(L);
  closed = 0;
  load(T, "local function fail()\n"
          " local o <close> = setmetatable({},{__close=final})\n"
          " error('nested',0)\nend\n"
          "local function inner() local a=fail();return a end\n"
          "local function run() return 8 end\n"
          "local function watch(e)\n"
          " if e=='return' and debug.getinfo(2,'f').func==run then relay(inner) end\nend\n"
          "debug.sethook(watch,'r')\nlocal x=run()\nreturn x");
  int n = 0;
  printf("nested %d\n", protect);
  int rc = lua_resume(T, L, 0, &n);
  if (protect) {
    assert(rc == LUA_OK && n == 1 && lua_tointeger(T, 1) == 8 && closed == 1);
  } else {
    assert(rc == LUA_ERRRUN && n == 2 && !closed);
    lua_Debug bottom = info(T, 0), watch = info(T, 4), returning = info(T, 5);
    assert(bottom.name && !strcmp(bottom.name, "error"));
    assert(!strcmp(watch.namewhat, "hook") && returning.ntransfer == 1);
  }
  assert(lua_closethread(T, L) == rc && closed == 1);
  lua_pop(L, 1);
  lua_gc(L, LUA_GCCOLLECT);
}

int main(void) {
  Ledger ledger = {0};
  lua_State *L = lua_newstate(tracked_alloc, &ledger, 432);
  assert(L);
  luaL_openselectedlibs(L, LUA_GLIBK | LUA_DBLIBK, 0);
  lua_register(L, "echo", echo);
  lua_register(L, "relay", relay);
  lua_register(L, "final", final);
  for (mode = C_CALL; mode <= COUNT; ++mode) {
    native(L, 0);
    native(L, 1);
    if (mode != COUNT) lua_hook(L);
  }
  for (protect = 0; protect <= 1; ++protect) nested(L);
  lua_close(L);
  assert(!ledger.live && !ledger.bytes);
  return 0;
}

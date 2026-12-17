/* A failing unprotected sibling transfers to the protected main thread.
 * Keep each intermediate coroutine rooted in 'held', including wrap's
 * hidden thread. Inspect it only after the outer protected call returns.
 * Compile once per engine, using its public headers and static archive.
 * Run without arguments for the full matrix and compare stdout bytewise.
 * One case: ./host 4 2 1 2 1 1 0 (arguments documented above run). */
#include "lauxlib.h"
#include "lualib.h"
#include <assert.h>
#include <stdio.h>
#include <stdlib.h>

#ifdef NDEBUG
#error "This test requires assertions"
#endif

static lua_State *sibling;
static int raises, closed, next_close, sync_returns, close_error;
static int panic_report(lua_State *L) {
  fprintf(stderr, "panic sibling=%d status=%d\n", L == sibling, lua_status(L));
  _Exit(3);
}

static int transfer(lua_State *L) {
  assert(lua_gettop(L) == 2 && lua_istable(L, 1) && lua_tointeger(L, 2) == 17);
  ++raises;
  lua_pushvalue(L, 1);
  lua_xmove(L, sibling, 1);
  return lua_error(sibling);
}

/* The non-yieldable wrapper is entered only after any required yields. */
static int sync_call(lua_State *L) {
  assert(lua_gettop(L) == 1 && lua_isfunction(L, 1));
  int rc = lua_pcall(L, 0, 1, 0);
  ++sync_returns;
  lua_pushboolean(L, rc == LUA_OK);
  lua_insert(L, 1);
  return 2;
}

static int note_close(lua_State *L) {
  int id = (int)luaL_checkinteger(L, 1);
  printf(" close%d", id);
  assert(id == next_close && lua_isnoneornil(L, 2));
  ++closed;
  if (id == close_error) {
    lua_getglobal(L, "close_token");
    return lua_error(L);
  }
  return 0;
}

static const char script[] =
  "local depth,wrap,protect,root,pause,inner=...\n"
  "held={}; token={}; close_token={}; handlers=0\n"
  "local function handler(e) handlers=handlers+1; return e end\n"
  "local function call(kind,f)\n"
  " if kind==0 then return f() end\n"
  " if kind==1 then return pcall(f) end\n"
  " if kind==2 then return xpcall(f,handler) end\n"
  " return sync_call(f)\n"
  "end\n"
  "local run\n"
  "local function spawn(d)\n"
  " local function body() return run(d) end\n"
  " local step\n"
  " if wrap==1 or (wrap==2 and d%2==0) then step=coroutine.wrap(body)\n"
  " else local co=coroutine.create(body)\n"
  "  step=function() local ok,r=coroutine.resume(co); assert(ok,r); return r end\n"
  " end\n"
  " if pause then\n"
  "  assert(step()=='ready')\n"
  "  if d<depth then coroutine.yield('ready') end\n"
  " end\n"
  " if inner and d<depth then return sync_call(step) end\n"
  " return step()\n"
  "end\n"
  "run=function(d)\n"
  " held[d]=coroutine.running()\n"
  " local guard <close> = setmetatable({}, {__close=function(_,e) note_close(d,e) end})\n"
  " local function work()\n"
  "  if d>0 then return spawn(d-1) end\n"
  "  if pause then coroutine.yield('ready') end\n"
  "  local function fail() return transfer(token,17) end\n"
  "  if inner then return sync_call(fail) end\n"
  "  return fail()\n"
  " end\n"
  " return call(protect,work)\n"
  "end\n"
  "return call(root,function() return spawn(depth) end)\n";

static lua_State *held(lua_State *L, int d) {
  lua_getglobal(L, "held");
  lua_rawgeti(L, -1, d);
  lua_State *T = lua_tothread(L, -1);
  assert(T && T != L);
  lua_pop(L, 2);
  return T;
}

static void reuse(lua_State *L, lua_State *T) {
  assert(lua_status(T) == LUA_OK && lua_gettop(T) == 0);
  assert(luaL_loadstring(T, "local n=coroutine.yield(18);return n+1") == LUA_OK);
  int n = -1;
  assert(lua_resume(T, L, 0, &n) == LUA_YIELD && n == 1 && lua_tointeger(T, -1) == 18);
  lua_pop(T, 1);
  lua_pushinteger(T, 41);
  assert(lua_resume(T, L, 1, &n) == LUA_OK && n == 1 && lua_tointeger(T, -1) == 42);
  assert(lua_closethread(T, L) == LUA_OK && lua_gettop(T) == 0);
}

static int expected_top(int d, int wrap) {
  /* The leaf was in transfer(token,17). A parent in coroutine.resume
   * retains the child as argument 1. A wrap thunk has no arguments. */
  if (d == 0) return 2;
  return (wrap == 1 || (wrap == 2 && (d-1)%2 == 0)) ? 0 : 1;
}

/* depth counts edges below the first child, not the main thread.
 * wrap: 0 resume, 1 wrap, 2 mixed. protect/root: 0 direct, 1 pcall,
 * 2 xpcall; root 3 uses C lua_pcall. inner wraps the final, non-yielding
 * leg of each child resume and the leaf transfer in plain C lua_pcall.
 * pause yields once at every level. fail_close makes a single __close
 * fail during explicit cleanup, independently of the original transfer. */
static void run(int depth, int wrap, int protect, int root,
                int pause, int inner, int fail_close) {
  assert(depth >= 0 && depth <= 8 && wrap >= 0 && wrap <= 2);
  assert(protect >= 0 && protect <= 2 && root >= 0 && root <= 3);
  assert((unsigned)pause <= 1 && (unsigned)inner <= 1 && (unsigned)fail_close <= 1);
  lua_State *L = luaL_newstate();
  assert(L);
  luaL_openlibs(L);
  lua_atpanic(L, panic_report);
  raises = closed = sync_returns = 0;
  next_close = -1;
  close_error = fail_close ? depth / 2 : -1;
  sibling = lua_newthread(L);  /* stays rooted at main slot 1 */
  lua_register(L, "transfer", transfer);
  lua_register(L, "sync_call", sync_call);
  lua_register(L, "note_close", note_close);
  printf("depth=%d wrap=%d protect=%d root=%d pause=%d inner=%d fail_close=%d",
         depth, wrap, protect, root, pause, inner, fail_close);
  assert(luaL_loadbuffer(L, script, sizeof script - 1, "=retained") == LUA_OK);
  lua_pushinteger(L, depth);
  lua_pushinteger(L, wrap);
  lua_pushinteger(L, protect);
  lua_pushinteger(L, root);
  lua_pushboolean(L, pause);
  lua_pushboolean(L, inner);
  int rc = lua_pcall(L, 6, LUA_MULTRET, 0);
  printf(" rc=%d top=%d sync=%d", rc, lua_gettop(L), sync_returns);
  assert(rc == (root ? LUA_OK : LUA_ERRRUN));
  assert(lua_gettop(L) == (root ? 3 : 2));
  if (root) assert(lua_isboolean(L, 2) && !lua_toboolean(L, 2));
  lua_getglobal(L, "token");
  assert(lua_istable(L, -1) && lua_rawequal(L, -1, -2));
  assert(lua_status(sibling) == LUA_ERRRUN && lua_gettop(sibling) == 1);
  assert(lua_topointer(sibling, 1) == lua_topointer(L, -1));
  lua_settop(L, 1);
  lua_getglobal(L, "handlers");
  assert(lua_tointeger(L, -1) == 0);
  lua_pop(L, 1);
  assert(raises == 1 && !closed && sync_returns == (root == 3));
  for (int i = 0; i <= depth; ++i) {
    lua_State *T = held(L, i);
    printf(" t%d=%d/%d", i, lua_status(T), lua_gettop(T));
    assert(lua_status(T) == LUA_OK);
    assert(lua_gettop(T) == expected_top(i, wrap));
  }
  assert(luaL_dostring(L,
    "for _,t in pairs(held) do assert(coroutine.status(t)=='normal') end") == LUA_OK);
  lua_gc(L, LUA_GCCOLLECT);
  for (int i = 0; i <= depth; ++i) {
    lua_State *T = held(L, i);
    assert(lua_status(T) == LUA_OK && lua_gettop(T) == expected_top(i, wrap));
    next_close = i;
    int status = lua_closethread(T, L);
    if (i == close_error) {
      assert(status == LUA_ERRRUN && lua_status(T) == LUA_OK && lua_gettop(T) == 1);
      lua_xmove(T, L, 1);
      lua_getglobal(L, "close_token");
      assert(lua_rawequal(L, -1, -2));
      lua_pop(L, 2);
    } else assert(status == LUA_OK);
    assert(closed == i + 1);
    reuse(L, T);
  }
  assert(lua_closethread(sibling, L) == LUA_ERRRUN);
  assert(lua_gettop(sibling) == 1 && lua_status(sibling) == LUA_OK);
  lua_xmove(sibling, L, 1);
  lua_getglobal(L, "token");
  assert(lua_rawequal(L, -1, -2));
  lua_pop(L, 2);
  reuse(L, sibling);
  assert(lua_gettop(L) == 1);
  assert(luaL_dostring(L,
    "assert(handlers==0); for _,t in pairs(held) do "
    "assert(coroutine.status(t)=='dead') end") == LUA_OK);
  lua_close(L);
  puts(" OK");
}

int main(int argc, char **argv) {
  setbuf(stdout, NULL);
  if (argc == 8) {
    run(atoi(argv[1]), atoi(argv[2]), atoi(argv[3]), atoi(argv[4]),
        atoi(argv[5]), atoi(argv[6]), atoi(argv[7]));
    return 0;
  }
  assert(argc == 1);
  for (int d = 0; d <= 8; d += 4)
    for (int wrap = 0; wrap <= 2; ++wrap)
      for (int protect = 0; protect <= 2; ++protect)
        for (int root = 0; root <= 3; ++root)
          for (int pause = 0; pause <= 1; ++pause)
            for (int inner = 0; inner <= 1; ++inner)
              for (int fail = 0; fail <= 1; ++fail)
                run(d, wrap, protect, root, pause, inner, fail);
  return 0;
}

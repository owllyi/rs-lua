/* Compare the fetch after a suspended hook, including a changed mask or
 * count period. A pending skip belongs to the interrupted Lua frame. */
#include "alloc.h"
#include "lauxlib.h"
#include <stdio.h>
#include <stdint.h>

/* Each fixed chunk stays live and immutable until after lua_close. */
typedef struct {
  _Alignas(uint32_t) char bytes[2048];
  size_t n;
} Image;

static int save(lua_State *L, const void *p, size_t n, void *ud) {
  (void)L;
  Image *image = ud;
  assert(n <= sizeof image->bytes - image->n);
  if (n) memcpy(image->bytes + image->n, p, n);
  image->n += n;
  return 0;
}

static int phase, events;
static void watch(lua_State *T, lua_Debug *ar) {
  int event = ar->event;
  assert(lua_getinfo(T, "lr", ar));
  printf("%d %d %d %d %d %d\n", phase, ++events, event, ar->currentline,
         ar->ftransfer, ar->ntransfer);
  if (!phase && event == LUA_HOOKCOUNT) {
    phase = 1;
    assert(lua_yield(T, 0) == 0);
  }
}

/* Keep a separate fixed image per function. Both iterations over the
 * hook modes must execute the same code, including the paired branches. */
static const char *const programs[] = {
  "local a=40\n a=a+1\n a=a+1\n a=a+1\n a=a+1\n a=a+1\n return a\n",
  "local function f(a)\n a=a+1\n a=a+1\n return a\nend\n"
  "local v=f(40)\n v=v+1\n v=v+1\n v=v+1\n return v\n",
  "local function f(...)\n local x=...\n for i=1,3 do\n"
  "  if i~=2 then x=x+i end\n end\n return x\nend\nreturn f(41)\n",
  "local function iter(n,i)\n if i<n then return i+1 end\nend\n"
  "local x=39\n for i in iter,3,0 do x=x+i end\nreturn x\n",
};
enum { PROGRAM_COUNT = sizeof programs / sizeof programs[0] };

static void run(lua_State *L, int mask, int interval, int program, Image *image) {
  const char *source = programs[program];
  lua_State *T = lua_newthread(L);
  assert(T && luaL_loadstring(T, source) == LUA_OK);
  if (image) {
    if (!image->n) assert(lua_dump(T, save, image, 0) == LUA_OK);
    lua_pop(T, 1);
    assert(luaL_loadbufferx(T, image->bytes, image->n, "=fixed", "B") == LUA_OK);
  }
  phase = events = 0;
  printf("mask %d interval %d program %d\n", mask, interval, program);
  lua_sethook(T, watch, LUA_MASKCOUNT | LUA_MASKCALL, 1);
  int n = -1;
  assert(lua_resume(T, L, 0, &n) == LUA_YIELD && n == 0 && phase == 1);
  assert(lua_checkstack(T, 512));
  lua_gc(L, LUA_GCCOLLECT);
  lua_sethook(T, watch, mask, interval);
  lua_pushinteger(T, 999); /* The hook resume discards these arguments. */
  assert(lua_resume(T, L, 1, &n) == LUA_OK && n == 1);
  assert(lua_tointeger(T, -1) == 45);
  lua_pop(L, 1);
  lua_gc(L, LUA_GCCOLLECT);
}

int main(void) {
  Ledger a = {0};
  lua_State *L = lua_newstate(tracked_alloc, &a, 37);
  assert(L);
  Image images[PROGRAM_COUNT] = {0};
  for (int fixed = 0; fixed <= 1; ++fixed) {
    printf("fixed %d\n", fixed);
    for (int program = 0; program < PROGRAM_COUNT; ++program) {
      Image *img = fixed ? &images[program] : NULL;
      run(L, LUA_MASKCOUNT, 1, program, img);
      run(L, LUA_MASKCOUNT, 3, program, img);
      run(L, LUA_MASKCOUNT, 5, program, img);
      run(L, LUA_MASKLINE | LUA_MASKCOUNT | LUA_MASKCALL | LUA_MASKRET, 3, program, img);
      run(L, LUA_MASKCALL | LUA_MASKRET, 0, program, img);
      run(L, 0, 0, program, img);
    }
  }
  lua_close(L);
  assert(!a.live && !a.bytes);
}

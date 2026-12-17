/* Stress the test-only graph walk across mutator-visible collector phases. */
#include "lauxlib.h"
#include "lualib.h"
#include <assert.h>
#include <stdbool.h>
#include <stdio.h>

extern bool rs_test_checkmemory(const lua_State *);
static int probes;
static int verify(lua_State *L) {
  if (!rs_test_checkmemory(L))
    return luaL_error(L, "heap check failed at probe %d", probes);
  probes++;
  return 0;
}

int main(void) {
  lua_State *L = luaL_newstate();
  assert(L != NULL);
  luaL_openlibs(L);
  lua_pushcfunction(L, verify);
  lua_setglobal(L, "verify");
  const char *script =
    "local t, keys, weak = {}, {}, setmetatable({}, {__mode='kv'})\n"
    "local co = coroutine.create(function ()\n"
    "  local token <close> = setmetatable({}, {__close=function() verify() end})\n"
    "  local n = 10\n"
    "  local function incr() n=n+1 end\n"
    "  while true do incr() verify() coroutine.yield(incr) end\n"
    "end)\n"
    "for _,mode in ipairs{'generational','incremental','generational'} do\n"
    "  collectgarbage(mode)\n"
    "  for i=1,128 do\n"
    "    local ok, fn = coroutine.resume(co)\n"
    "    assert(ok, fn)\n"
    "    local k = {i, fn}\n"
    "    keys[i%16] = k\n"
    "    weak[k] = {k}\n"
    "    t[i%20] = { k, [k]=fn, string.rep('x',64) }\n"
    "    if i%4==0 then t[i%20]=nil end\n"
    "    collectgarbage('step',1)\n"
    "    verify()\n"
    "  end\n"
    "end\n"
    "assert(coroutine.close(co))\n"
    "collectgarbage('collect') verify()\n";
  if (luaL_dostring(L, script) != LUA_OK) {
    fprintf(stderr, "%s\n", lua_tostring(L, -1));
    return 1;
  }
  assert(probes == 770);
  /* A pending deletion still compares string contents. Its key must be
   * valid until traversal clears the tag, including on an old table. */
  const char *deleted =
    "for _,mode in ipairs{'incremental','generational'} do\n"
    "  collectgarbage(mode)\n"
    "  for _,weak in ipairs{'', 'k', 'v', 'kv'} do\n"
    "    local t = setmetatable({}, {__mode=weak})\n"
    "    collectgarbage('collect')\n"
    "    for i=1,128 do\n"
    "      local key = string.rep('k', 100 + i%11)\n"
    "      t[key] = {key}\n"
    "      if i%3==0 then collectgarbage('step',1) end\n"
    "      t[key] = nil\n"
    "      key = nil\n"
    "      verify()\n"
    "      collectgarbage('step',i%7)\n"
    "      verify()\n"
    "      key = string.rep('k', 100 + i%11)\n"
    "      t[key] = i\n"
    "      assert(t[key] == i)\n"
    "      t[key] = nil\n"
    "    end\n"
    "    collectgarbage('collect') verify()\n"
    "  end\n"
    "end\n";
  if (luaL_dostring(L, deleted) != LUA_OK) {
    fprintf(stderr, "%s\n", lua_tostring(L, -1));
    return 1;
  }
  assert(probes == 770 + 8 * (2 * 128 + 1));
  lua_close(L);
  printf("heap graph checks %d\n", probes);
  return 0;
}

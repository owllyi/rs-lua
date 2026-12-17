/* Bound compiler arrays separately from the active register limit.
 * Load the generated text and discard the compiled closure. */
#include "lauxlib.h"
#include "lua.h"
#include <stdio.h>
#include <string.h>

static char source[1024 * 1024];
static int passed, total;

static void check(lua_State *L, const char *head, const char *unit, size_t count,
                  const char *tail, int expected, const char *error) {
  size_t start = strlen(head), width = strlen(unit), end = strlen(tail);
  total++;
  if (start + width * count + end >= sizeof source) return;
  memcpy(source, head, start);
  size_t n = start;
  for (size_t i = 0; i < count; i++) {
    memcpy(source + n, unit, width);
    n += width;
  }
  memcpy(source + n, tail, end);
  n += end;
  int status = luaL_loadbufferx(L, source, n, "=limits", "t");
  const char *actual = lua_type(L, -1) == LUA_TSTRING ? lua_tostring(L, -1) : NULL;
  if (status == expected && lua_gettop(L) == 1 &&
      (error ? actual && !strcmp(actual, error) : lua_isfunction(L, -1)))
    passed++;
  else
    fprintf(stderr, "case %d: got %d, expected %d: %s\n", total, status,
            expected, actual ? actual : "(no error text)");
  lua_settop(L, 0);
}

int main(void) {
  const char *locals = "too many local variables (limit is 32767)";
  lua_State *L = luaL_newstate();
  if (!L) return 2;
  for (size_t n = 32766; n <= 32768; n++) {
    int status = n > 32767 ? LUA_ERRRUN : LUA_OK;
    const char *msg = status == LUA_OK ? NULL : locals;
    check(L, "", "do local x=1 end\n", n, "", status, msg);
    check(L, "local outer\nreturn function()\n", "do local x=1 end\n", n,
          "return outer end", status, msg);
  }
  check(L, "", "do local x end\n", 32767, "local y<const> = 1", LUA_OK, NULL);
  check(L, "", "do local x end\n", 32767, "local y", LUA_ERRRUN, locals);
  check(L, "", "", 0, "local =", LUA_ERRSYNTAX,
        "limits:1: <name> expected near '='");
  /* Use a single declaration list. Repeating a one-name statement
   * would make the reference parser rescan all prior globals each time. */
  const char *decl = "too many variable declarations (limit is 32767)";
  static const struct {
    size_t active;
    const char *tail;
  } cases[] = {
    {32766, ""},
    {32765, "local y<const> = 1"},
    {32765, "do local y end do global z end do local z end"},
    {32765, "global function f() end"},
    {32764, "local f = function(x) return x end"},
    {32764, "local f = function(...) return ... end"},
    {32764, "local x,y = 1,2"},
    {32763, "for i=1,1 do end"},
    {32762, "for i in function() end do end"},
  };
  for (size_t i = 0; i < sizeof cases / sizeof cases[0]; i++) {
    char suffix[128];
    snprintf(suffix, sizeof suffix, "\n%s", cases[i].tail);
    check(L, "global a", ",a", cases[i].active - 1, suffix, LUA_OK, NULL);
    check(L, "global a", ",a", cases[i].active, suffix, LUA_ERRRUN, decl);
  }
  lua_close(L);
  printf("%d/%d parser array limits and raw runtime diagnostics\n", passed, total);
  return passed != total;
}

/* Linux link-time probe only. Never link into a distributed library. */
#include "lua.h"
#include <stdlib.h>
extern int __real_rs_invoke_c(lua_State *, lua_CFunction);
extern int rs_base_type(lua_State *), rs_math_abs(lua_State *);
extern int rs_wrap_base_type(lua_State *), rs_wrap_math_abs(lua_State *);
static int direct;
__attribute__((constructor)) static void select_route(void) {
  const char *s = getenv("PROBE_DIRECT");
  direct = s && s[0] == '1';
}
int __wrap_rs_invoke_c(lua_State *L, lua_CFunction f) {
  if (f == rs_wrap_base_type && direct) return rs_base_type(L);
  if (f == rs_wrap_math_abs && direct) return rs_math_abs(L);
  return __real_rs_invoke_c(L, f);
}

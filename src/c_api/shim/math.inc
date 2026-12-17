/* Lua math callbacks return to C before raising any Lua error.  Each
 * function has its own address, as required for light C functions. */
#include "lualib.h"

#define MATH_ENTRY(name, entry)                              \
  extern int rs_math_##name(lua_State *);                    \
  int entry(lua_State *L) {                                  \
    int count = rs_math_##name(L);                           \
    if (count < 0) raise_status(L, -count);                  \
    return count;                                            \
  }

#define MATH_FUNCTION(name) MATH_ENTRY(name, rs_wrap_math_##name)
MATH_ENTRY(open, luaopen_math)
MATH_FUNCTION(abs)
MATH_FUNCTION(acos)
MATH_FUNCTION(asin)
MATH_FUNCTION(atan)
MATH_FUNCTION(ceil)
MATH_FUNCTION(cos)
MATH_FUNCTION(deg)
MATH_FUNCTION(exp)
MATH_FUNCTION(tointeger)
MATH_FUNCTION(floor)
MATH_FUNCTION(fmod)
MATH_FUNCTION(frexp)
MATH_FUNCTION(ult)
MATH_FUNCTION(ldexp)
MATH_FUNCTION(log)
MATH_FUNCTION(max)
MATH_FUNCTION(min)
MATH_FUNCTION(modf)
MATH_FUNCTION(rad)
MATH_FUNCTION(sin)
MATH_FUNCTION(sqrt)
MATH_FUNCTION(tan)
MATH_FUNCTION(type)
MATH_FUNCTION(random)
MATH_FUNCTION(randomseed)
#undef MATH_FUNCTION
#undef MATH_ENTRY

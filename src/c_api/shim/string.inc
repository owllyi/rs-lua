/* Register only these C callbacks. The Rust frame has returned before
 * raise_status can transfer control to the host protection point. */
#define STRING_CALLBACK(name)                                              \
  extern int rs_string_##name(lua_State *);                                \
  int rs_wrap_string_##name(lua_State *L) {                                \
    int result = rs_string_##name(L);                                      \
    if (result < 0) raise_status(L, -result);                              \
    return result;                                                         \
  }

STRING_CALLBACK(byte)
STRING_CALLBACK(char)
STRING_CALLBACK(dump)
STRING_CALLBACK(find)
STRING_CALLBACK(format)
STRING_CALLBACK(match)
STRING_CALLBACK(gmatch)
STRING_CALLBACK(next)
STRING_CALLBACK(gsub)
STRING_CALLBACK(len)
STRING_CALLBACK(lower)
STRING_CALLBACK(pack)
STRING_CALLBACK(packsize)
STRING_CALLBACK(unpack)
STRING_CALLBACK(rep)
STRING_CALLBACK(reverse)
STRING_CALLBACK(sub)
STRING_CALLBACK(upper)
STRING_CALLBACK(__add)
STRING_CALLBACK(__sub)
STRING_CALLBACK(__mul)
STRING_CALLBACK(__mod)
STRING_CALLBACK(__pow)
STRING_CALLBACK(__div)
STRING_CALLBACK(__idiv)
STRING_CALLBACK(__unm)
#undef STRING_CALLBACK

/* Default alignment for a bare '!' follows the Lua C configuration. */
const size_t rs_string_maxalign = _Alignof(union { LUAI_MAXALIGN; });

extern int rs_string_open(lua_State *);
int luaopen_string(lua_State *L) {
  int result = rs_string_open(L);
  if (result < 0) raise_status(L, -result);
  return result;
}

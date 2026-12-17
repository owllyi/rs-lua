/* Each Lua C function needs its own identity. Only these wrappers can
 * jump, after the Rust implementation returned a negative status. */
static int utf8_result(lua_State *L, int n) {
  if (n < 0) raise_status(L, -n);
  return n;
}

#define UTF8_CALLBACK(name) \
  extern int rs_utf8_##name(lua_State *); \
  static int utf8_##name(lua_State *L) { \
    return utf8_result(L, rs_utf8_##name(L)); \
  } \
  const lua_CFunction rs_utf8_fn_##name = utf8_##name

UTF8_CALLBACK(offset);
UTF8_CALLBACK(codepoint);
UTF8_CALLBACK(char);
UTF8_CALLBACK(len);
UTF8_CALLBACK(codes);
UTF8_CALLBACK(strict);
UTF8_CALLBACK(lax);
#undef UTF8_CALLBACK

extern int rs_luaopen_utf8(lua_State *);
int luaopen_utf8(lua_State *L) {
  return utf8_result(L, rs_luaopen_utf8(L));
}

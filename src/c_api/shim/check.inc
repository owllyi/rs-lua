/* The variadic entry points always end their own copy of the argument
 * list before a possible jump. Lua 5.5 lua_pushvfstring never throws. */
#include "lauxlib.h"
#include <stdarg.h>

extern int rs_aux_memory(lua_State *);
extern const char *rs_aux_format(lua_State *, const char *, va_list *, _Bool);

const char *lua_pushvfstring(lua_State *L, const char *fmt, va_list args) {
  va_list copy;
  va_copy(copy, args);
  const char *s = rs_aux_format(L, fmt, &copy, 0);
  va_end(copy);
  return s;
}

const char *lua_pushfstring(lua_State *L, const char *fmt, ...) {
  va_list args;
  va_start(args, fmt);
  const char *s = rs_aux_format(L, fmt, &args, 0);
  va_end(args);
  if (!s) raise_status(L, rs_aux_memory(L));
  return s;
}

int luaL_error(lua_State *L, const char *fmt, ...) {
  va_list args;
  va_start(args, fmt);
  const char *s = rs_aux_format(L, fmt, &args, 1);
  va_end(args);
  raise_status(L, s ? LUA_ERRRUN : rs_aux_memory(L));
}

extern int rs_aux_where(lua_State *, int);
extern int rs_aux_checkstack(lua_State *, int, const char *);
extern int rs_aux_checkversion(lua_State *, lua_Number, size_t);

void luaL_where(lua_State *L, int level) {
  CHECK(rs_aux_where(L, level));
}
void luaL_checkstack(lua_State *L, int space, const char *message) {
  CHECK(rs_aux_checkstack(L, space, message));
}
void luaL_checkversion_(lua_State *L, lua_Number version, size_t sizes) {
  CHECK(rs_aux_checkversion(L, version, sizes));
}

extern int rs_aux_argerror(lua_State *, int, const char *);
extern int rs_aux_typeerror(lua_State *, int, const char *);
extern int rs_aux_checktype(lua_State *, int, int);
extern int rs_aux_checkany(lua_State *, int);
extern int rs_aux_integer(lua_State *, int, _Bool, lua_Integer, lua_Integer *);
extern int rs_aux_number(lua_State *, int, _Bool, lua_Number, lua_Number *);
extern int rs_aux_string(lua_State *, int, _Bool, const char *, size_t *, const char **);
extern int rs_aux_checkoption(lua_State *, int, const char *, const char *const [], int *);

int luaL_argerror(lua_State *L, int arg, const char *message) {
  raise_status(L, rs_aux_argerror(L, arg, message));
}
int luaL_typeerror(lua_State *L, int arg, const char *type) {
  raise_status(L, rs_aux_typeerror(L, arg, type));
}
void luaL_checktype(lua_State *L, int arg, int type) {
  CHECK(rs_aux_checktype(L, arg, type));
}
void luaL_checkany(lua_State *L, int arg) {
  CHECK(rs_aux_checkany(L, arg));
}
lua_Integer luaL_checkinteger(lua_State *L, int arg) {
  lua_Integer out;
  CHECK(rs_aux_integer(L, arg, 0, 0, &out));
  return out;
}
lua_Integer luaL_optinteger(lua_State *L, int arg, lua_Integer def) {
  lua_Integer out;
  CHECK(rs_aux_integer(L, arg, 1, def, &out));
  return out;
}
lua_Number luaL_checknumber(lua_State *L, int arg) {
  lua_Number out;
  CHECK(rs_aux_number(L, arg, 0, 0, &out));
  return out;
}
lua_Number luaL_optnumber(lua_State *L, int arg, lua_Number def) {
  lua_Number out;
  CHECK(rs_aux_number(L, arg, 1, def, &out));
  return out;
}
const char *luaL_checklstring(lua_State *L, int arg, size_t *len) {
  const char *out;
  CHECK(rs_aux_string(L, arg, 0, NULL, len, &out));
  return out;
}
const char *luaL_optlstring(lua_State *L, int arg, const char *def, size_t *len) {
  const char *out;
  CHECK(rs_aux_string(L, arg, 1, def, len, &out));
  return out;
}
int luaL_checkoption(lua_State *L, int arg, const char *def, const char *const list[]) {
  int out;
  CHECK(rs_aux_checkoption(L, arg, def, list, &out));
  return out;
}

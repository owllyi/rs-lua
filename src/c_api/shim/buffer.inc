/* Any jump, including an error in the caller's value conversion, happens
 * with no Rust buffer operation in progress. */
#include "lauxlib.h"
#include <string.h>

extern int rs_buffer_prepare(luaL_Buffer *, size_t, char **);
extern int rs_buffer_add(luaL_Buffer *, const char *, size_t, _Bool);
extern int rs_buffer_replace(luaL_Buffer *, const char *, const char *, const char *);
extern int rs_buffer_finish(luaL_Buffer *);

static void buffer_check(lua_State *L, int rc) {
  if (rc == -1) luaL_error(L, "resulting string too large");
  if (rc != LUA_OK) raise_status(L, rc);
}
char *luaL_prepbuffsize(luaL_Buffer *B, size_t size) {
  char *p;
  buffer_check(B->L, rs_buffer_prepare(B, size, &p));
  return p;
}
char *luaL_buffinitsize(lua_State *L, luaL_Buffer *B, size_t size) {
  luaL_buffinit(L, B);
  return luaL_prepbuffsize(B, size);
}
void luaL_addlstring(luaL_Buffer *B, const char *p, size_t n) {
  buffer_check(B->L, rs_buffer_add(B, p, n, 0));
}
void luaL_addstring(luaL_Buffer *B, const char *p) {
  luaL_addlstring(B, p, strlen(p));
}
void luaL_addvalue(luaL_Buffer *B) {
  lua_State *L = B->L;
  size_t n;
  const char *p = lua_tolstring(L, -1, &n);
  buffer_check(L, rs_buffer_add(B, p, n, 1));
  lua_pop(L, 1);
}
void luaL_pushresult(luaL_Buffer *B) {
  buffer_check(B->L, rs_buffer_finish(B));
}
void luaL_pushresultsize(luaL_Buffer *B, size_t size) {
  luaL_addsize(B, size);
  luaL_pushresult(B);
}
void luaL_addgsub(luaL_Buffer *B, const char *s, const char *p, const char *r) {
  buffer_check(B->L, rs_buffer_replace(B, s, p, r));
}
const char *luaL_gsub(lua_State *L, const char *s, const char *p, const char *r) {
  luaL_Buffer B;
  luaL_buffinit(L, &B);
  luaL_addgsub(&B, s, p, r);
  luaL_pushresult(&B);
  return lua_tostring(L, -1);
}

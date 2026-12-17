/* Included by protect.c. A throw from a C debug hook must stop here, before
 * returning a normal status to the Rust interpreter. */
_Static_assert(LUA_IDSIZE == 60, "keep lua_Debug in sync with lhooks.rs");

int rs_invoke_hook(lua_State *L, lua_Hook hook, lua_Debug *ar) {
  Guard g;
  enter(&g,L);
  if (SAVE(g.env) == 0)
    hook(L, ar);
  leave(&g);
  return g.status;
}

extern int rs_getinfo(lua_State *, const char *, lua_Debug *, int *);
int lua_getinfo(lua_State *L, const char *what, lua_Debug *ar) {
  int ok;
  CHECK(rs_getinfo(L, what, ar, &ok));
  return ok;
}

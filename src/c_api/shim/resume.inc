/* Returning to this C frame ends every intervening Rust borrow before
 * longjmp. A suspended C continuation is later entered under a fresh guard. */
extern int rs_yieldk(lua_State *, int, lua_KContext, lua_KFunction);
extern int rs_pcallk(lua_State *, int, int, int, lua_KContext, lua_KFunction);
extern int rs_closethread(lua_State *, lua_State *);

int lua_yieldk(lua_State *L, int n, lua_KContext ctx, lua_KFunction k) {
  CHECK(rs_yieldk(L,n,ctx,k));
  return 0;
}
int lua_pcallk(lua_State *L,int n,int wanted,int handler,lua_KContext ctx,lua_KFunction k) {
  int rc=rs_pcallk(L,n,wanted,handler,ctx,k);
  if (rc<0) raise_status(L,-rc);
  return rc;
}
int lua_closethread(lua_State *L,lua_State *from) {
  int rc=rs_closethread(L,from);
  if (rc<0) raise_status(L,-rc);
  return rc;
}
int rs_invoke_k(lua_State *L,lua_KFunction k,int status,lua_KContext ctx) {
  Guard g;
  int result;
  enter(&g,L);
  if (SAVE(g.env)==0) {
    result=k(L,status,ctx);
    if (result<0) result=-LUA_ERRRUN;
  } else result=-g.status;
  leave(&g);
  return result;
}

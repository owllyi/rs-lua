extern int rs_newuserdatauv(lua_State *,size_t,int,void **);
void *lua_newuserdatauv(lua_State *L,size_t len,int n) {
  void *p;
  CHECK(rs_newuserdatauv(L,len,n,&p));
  return p;
}
extern int rs_aux_udata(lua_State *,int,const char *,int,void **);
void *luaL_checkudata(lua_State *L,int i,const char *name) {
  void *p;
  CHECK(rs_aux_udata(L,i,name,1,&p));
  return p;
}
void *luaL_testudata(lua_State *L,int i,const char *name) {
  void *p;
  CHECK(rs_aux_udata(L,i,name,0,&p));
  return p;
}

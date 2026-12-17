/* Propagate errors from the message handler only after returning from Rust. */
extern int rs_cli_message(lua_State *);
int rs_wrap_cli_message(lua_State *L) {
  CHECK(rs_cli_message(L));
  return 1;
}

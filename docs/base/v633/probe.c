typedef struct lua_State lua_State;
/* The driver supplies exactly one or two arguments, respectively. */
int luaopen_one(lua_State *L) { (void)L; return 1; }
int luaopen_two(lua_State *L) { (void)L; return 2; }

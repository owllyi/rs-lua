/* Dedicated observation build. Reuse the unchanged driver, script array and
 * protected runner. The normal test executable does not install this hook. */
#define main official_main
#include "official_api.c"
#undef main

static double pick(lua_State *L, lua_Debug *ar, const char *want) {
  double last = -1;
  for (int i = 1; ; ++i) {
    const char *s = lua_getlocal(L,ar,i);
    if (!s) break;
    if (!strcmp(s,want) && lua_isnumber(L,-1)) last = lua_tonumber(L,-1);
    lua_pop(L,1);
  }
  return last;
}

static void sample(lua_State *L, lua_Debug *ar) {
  int line = ar->currentline;
  if (line==580) {
    double m1 = pick(L,ar,"m1"), m2 = pick(L,ar,"m2");
    printf(":%d m1=%.0f m2=%.0f delta=%.0f\n",line,m1,m2,m2-m1);
  } else if (line==920||line==923||line==928||line==930||line==937||line==939||line==941) {
    double x = pick(L,ar,"x");
    double m = lua_gc(L,LUA_GCCOUNT)*1024.0+lua_gc(L,LUA_GCCOUNTB);
    printf(":%d delta=%.0f\n",line,m-1024*x);
  } else if (line==1005) {
    printf(":%d count=%.0f\n",line,pick(L,ar,"count"));
  }
}
int main(int argc, char **argv) {
  if (argc!=2 || (strcmp(argv[1],"fixed") && strcmp(argv[1],"finalizers"))) return 2;
  for (size_t i=0; i<sizeof scripts/sizeof *scripts; ++i) {
    if (strcmp(argv[1],scripts[i].name)) continue;
    lua_State *L = luaL_newstate();
    if (!L) return 2;
    lua_sethook(L,sample,LUA_MASKLINE,0);
    int rc=run(L,&scripts[i]);
    lua_close(L);
    return rc;
  }
  return 2;
}

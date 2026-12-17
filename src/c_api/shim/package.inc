#include "lualib.h"
#ifdef _WIN32
#define WIN32_LEAN_AND_MEAN
#include <windows.h>
const int rs_package_dlopen_flags[2] = {0, 0};
void *rs_win_open(const char *path, int flags) {
  (void)flags;
  return LoadLibraryExA(path, NULL, LOAD_LIBRARY_SEARCH_DEFAULT_DIRS);
}
void *rs_win_sym(void *handle, const char *name) {
  return (void *)GetProcAddress((HMODULE)handle, name);
}
int rs_win_close(void *handle) { return FreeLibrary((HMODULE)handle) ? 0 : -1; }
char *rs_win_error(void) {
  static _Thread_local char message[512];
  DWORD code = GetLastError();
  if (!FormatMessageA(FORMAT_MESSAGE_FROM_SYSTEM | FORMAT_MESSAGE_IGNORE_INSERTS,
                      NULL, code, 0, message, sizeof message, NULL))
    return "Windows loader error";
  return message;
}
#else
#include <dlfcn.h>

/* Export platform constants without assuming their numeric ABI in Rust. */
const int rs_package_dlopen_flags[2] = {
  RTLD_NOW | RTLD_LOCAL, RTLD_NOW | RTLD_GLOBAL
};
#endif

/* The VM calls these wrappers inside its C protection point. */
static int package_result(lua_State *L, int n) {
  if (n < 0) raise_status(L, -n);
  return n;
}

#define PACKAGE_CALLBACK(name) \
  extern int rs_package_##name(lua_State *); \
  static int package_##name(lua_State *L) { \
    return package_result(L, rs_package_##name(L)); \
  } \
  const lua_CFunction rs_package_fn_##name = package_##name

PACKAGE_CALLBACK(loadlib);
PACKAGE_CALLBACK(searchpath);
PACKAGE_CALLBACK(preload);
PACKAGE_CALLBACK(lua);
PACKAGE_CALLBACK(c);
PACKAGE_CALLBACK(croot);
PACKAGE_CALLBACK(require);
#undef PACKAGE_CALLBACK

extern int rs_luaopen_package(lua_State *);
int luaopen_package(lua_State *L) {
  return package_result(L, rs_luaopen_package(L));
}

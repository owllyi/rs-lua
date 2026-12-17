import pathlib, ctypes, resource
P = pathlib.Path
lib = ctypes.CDLL('libseccomp.so.2')
lib.seccomp_init.restype = ctypes.c_void_p

def restrict():
    resource.setrlimit(resource.RLIMIT_AS, (256 << 20, 256 << 20))
    resource.setrlimit(resource.RLIMIT_CORE, (0, 0))
    ctx = ctypes.c_void_p(lib.seccomp_init(0x7fff0000))
    if not ctx: raise RuntimeError("seccomp_init failed")
    for s in b'socket socketpair fork vfork clone clone3 ptrace'.split():
        if lib.seccomp_rule_add(ctx, 0x50001, lib.seccomp_syscall_resolve_name(s), 0):
            raise RuntimeError()
    if lib.seccomp_load(ctx):
        raise RuntimeError()


def setup(pkg, pat):
    if pat.endswith('.so'):
        name = 'term_core' if pkg == 'lua-term' else pat[:-3]
        init = f'local m=assert(package.loadlib("{P(pat).resolve()}","luaopen_{name}"))()'
    else:
        path = next(P(pkg).glob(pat)).resolve()
        root = path.parent.parent if pkg in ('luatz', 'penlight') else path.parent
        init = f'package.path="{root}/?.lua;{root}/?/init.lua";package.loadlib=nil;local m=assert(loadfile("{path}","t"))("{path.stem}")'
    return 'os.execute=nil;os.remove=nil;os.rename=nil;io.popen=nil;io.open=nil;package.cpath="";' + init

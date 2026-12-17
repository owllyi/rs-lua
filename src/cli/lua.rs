//! Standalone interpreter. The library and its C callback guard are linked
//! from this package. No external Lua engine is needed.
mod readline;
use readline::{Readline, output};
use rs_lua::CLI_INTERRUPT;
use std::sync::atomic::Ordering;

const SIGINT: c_int = 2;
unsafe extern "C" {
    fn signal(sig: c_int, handler: usize) -> usize;
}

extern "C" fn interrupt(sig: c_int) {
    // A second Ctrl-C may terminate a non-interruptible native operation.
    unsafe { signal(sig, 0) };
    CLI_INTERRUPT.store(true, Ordering::Relaxed);
}
use std::{
    env,
    ffi::{CStr, CString, c_char, c_int, c_void},
    io::{self, IsTerminal, Write},
    process::ExitCode,
    ptr,
    sync::LazyLock,
};

type Lua = *mut c_void;
type Callback = unsafe extern "C" fn(Lua) -> c_int;
type Continuation = unsafe extern "C" fn(Lua, c_int, isize) -> c_int;
type Result<T> = std::result::Result<T, Vec<u8>>;
const MULTRET: c_int = -1;
const ERR_SYNTAX: c_int = 3;
const REGISTRY: c_int = -(c_int::MAX / 2 + 1000);
const TABLE: c_int = 5;
const VERSION: &[u8] = b"Lua 5.5.1  Copyright (C) 1994-2026 Lua.org, PUC-Rio\n";

unsafe extern "C" {
    fn luaL_newstate() -> Lua;
    fn lua_warning(l: Lua, msg: *const c_char, tocont: c_int);
    fn rs_luaL_openselectedlibs(l: Lua, load: c_int, preload: c_int) -> c_int;
    fn luaL_loadfilex(l: Lua, path: *const c_char, mode: *const c_char) -> c_int;
    fn luaL_loadbufferx(
        l: Lua,
        p: *const c_char,
        n: usize,
        name: *const c_char,
        mode: *const c_char,
    ) -> c_int;
    fn lua_close(l: Lua);
    fn lua_gettop(l: Lua) -> c_int;
    fn rs_pushcclosure(l: Lua, callback: Callback, n: c_int) -> c_int;
    fn rs_wrap_cli_message(l: Lua) -> c_int;
    fn lua_settop(l: Lua, idx: c_int);
    fn lua_checkstack(l: Lua, n: c_int) -> c_int;
    fn lua_rotate(l: Lua, idx: c_int, n: c_int);
    fn lua_rawgeti(l: Lua, idx: c_int, key: i64) -> c_int;
    fn lua_pushboolean(l: Lua, b: c_int);
    fn lua_tointegerx(l: Lua, idx: c_int, ok: *mut c_int) -> i64;
    fn lua_pushinteger(l: Lua, n: i64);
    fn lua_pushlightuserdata(l: Lua, p: *mut c_void);
    fn lua_toboolean(l: Lua, index: c_int) -> c_int;
    fn lua_pcallk(
        l: Lua,
        n: c_int,
        results: c_int,
        handler: c_int,
        ctx: isize,
        k: Option<Continuation>,
    ) -> c_int;
    fn lua_gc(l: Lua, what: c_int, ...) -> c_int;

    // Use the same status-returning operations as the C shim. A metamethod
    // failure during global lookup, assignment or length stays inside Lua.
    fn rs_l_tolstring(l: Lua, index: c_int, len: *mut usize, result: *mut *const c_char) -> c_int;
    fn rs_getfield(l: Lua, index: c_int, key: *const c_char, kind: *mut c_int) -> c_int;
    fn rs_setfield(l: Lua, index: c_int, key: *const c_char) -> c_int;
    fn rs_createtable(l: Lua, array: c_int, hash: c_int) -> c_int;
    fn rs_rawseti(l: Lua, index: c_int, key: i64) -> c_int;
    fn rs_len(l: Lua, index: c_int) -> c_int;
    fn rs_concat(l: Lua, n: c_int) -> c_int;
    fn rs_pushlstring(l: Lua, p: *const c_char, n: usize) -> *const c_char;
    fn rs_tolstring(l: Lua, index: c_int, n: *mut usize, status: *mut c_int) -> *const c_char;
}

enum Action<'a> {
    Eval(&'a [u8]),
    Require(&'a [u8]),
    Warnings,
}

#[derive(Default)]
struct Options<'a> {
    script: Option<usize>,
    version: bool,
    interactive: bool,
    ignore_env: bool,
    actions: Vec<Action<'a>>,
}

fn options(args: &[CString]) -> Result<Options<'_>> {
    let mut opt = Options::default();
    let mut i = 1;
    while let Some(arg) = args.get(i) {
        match arg.as_bytes() {
            b"--" => {
                opt.script = (i + 1 < args.len()).then_some(i + 1);
                break;
            }
            b"-" => {
                opt.script = Some(i);
                break;
            }
            b"-E" => opt.ignore_env = true,
            b"-v" => opt.version = true,
            b"-i" => {
                opt.interactive = true;
                opt.version = true;
            }
            b"-W" => opt.actions.push(Action::Warnings),
            [b'-', option @ (b'e' | b'l'), text @ ..] => {
                let value = if text.is_empty() {
                    i += 1;
                    args.get(i)
                        .map(|s| s.as_bytes())
                        .filter(|s| !s.starts_with(b"-"))
                        .ok_or_else(|| usage(program(args), arg))?
                } else {
                    text
                };
                opt.actions.push(if *option == b'e' {
                    Action::Eval(value)
                } else {
                    Action::Require(value)
                });
            }
            [b'-', ..] => return Err(usage(program(args), arg)),
            _ => {
                opt.script = Some(i);
                break;
            }
        }
        i += 1;
    }
    Ok(opt)
}

fn program(args: &[CString]) -> &CStr {
    if args[0].as_bytes().is_empty() {
        c"lua"
    } else {
        &args[0]
    }
}

fn usage(program: &CStr, option: &CStr) -> Vec<u8> {
    let option = option.to_bytes();
    let error = if matches!(option, b"-e" | b"-l") {
        [b"'", option, b"' needs argument"].concat()
    } else {
        [b"unrecognized option '", option, b"'"].concat()
    };
    [
        &error[..],
        b"\nusage: ",
        program.to_bytes(),
        br#" [options] [script [args]]
Available options are:
  -e stat   execute string 'stat'
  -i        enter interactive mode after executing 'script'
  -l mod    require library 'mod' into global 'mod'
  -l g=mod  require library 'mod' into global 'g'
  -v        show version information
  -E        ignore environment variables
  -W        turn warnings on
  --        stop handling options
  -         stop handling options and execute stdin"#,
    ]
    .concat()
}

fn message(program: Option<&CStr>, error: &[u8]) {
    let mut stderr = io::stderr().lock();
    if let Some(program) = program {
        let _ = stderr.write_all(program.to_bytes());
        let _ = stderr.write_all(b": ");
    }
    let message = error.split(|&b| b == 0).next().unwrap_or_default();
    let _ = stderr.write_all(message);
    let _ = stderr.write_all(b"\n");
}

struct State(Lua);

impl Drop for State {
    fn drop(&mut self) {
        unsafe { lua_close(self.0) };
    }
}

impl State {
    fn new() -> Result<Self> {
        let l = unsafe { luaL_newstate() };
        if l.is_null() {
            return Err(b"cannot create state: not enough memory".to_vec());
        }
        unsafe { lua_gc(l, 0) }; // stop collections until the environment is ready
        Ok(Self(l))
    }

    fn pop(&mut self, n: c_int) {
        unsafe { lua_settop(self.0, -n - 1) }
    }

    fn remove(&mut self, index: c_int) {
        unsafe { lua_rotate(self.0, index, -1) };
        self.pop(1);
    }

    fn string(&mut self, index: c_int) -> Option<Vec<u8>> {
        let (mut len, mut status) = (0, 0);
        let p = unsafe { rs_tolstring(self.0, index, &mut len, &mut status) };
        if p.is_null() {
            return None;
        }
        // Copy before changing the stack or calling any other Lua API.
        Some(unsafe { std::slice::from_raw_parts(p.cast(), len) }.to_vec())
    }

    fn check(&mut self, status: c_int) -> Result<()> {
        if status == 0 {
            return Ok(());
        }
        let error = self
            .string(-1)
            .unwrap_or_else(|| b"(error message not a string)".to_vec());
        unsafe { lua_settop(self.0, 0) };
        Err(error)
    }

    fn global(&mut self, name: &CStr) -> Result<c_int> {
        let mut kind = 0;
        self.check(unsafe { rs_getfield(self.0, 0, name.as_ptr(), &mut kind) })?;
        Ok(kind)
    }

    fn push(&mut self, arg: &[u8]) -> Result<()> {
        if unsafe { rs_pushlstring(self.0, arg.as_ptr().cast(), arg.len()) }.is_null() {
            return Err(b"not enough memory".to_vec());
        }
        Ok(())
    }

    fn call(&mut self, n: c_int, results: c_int) -> Result<()> {
        // Insert the message handler under the function and its arguments.
        // Keep the handler out of the results even for a multireturn call.
        let base = unsafe { lua_gettop(self.0) } - n;
        self.check(unsafe { rs_pushcclosure(self.0, rs_wrap_cli_message, 0) })?;
        unsafe { lua_rotate(self.0, base, 1) };
        CLI_INTERRUPT.store(false, Ordering::Relaxed);
        let previous = unsafe { signal(SIGINT, interrupt as *const () as usize) };
        let status = unsafe { lua_pcallk(self.0, n, results, base, 0, None) };
        if previous != usize::MAX {
            unsafe { signal(SIGINT, previous) };
        }
        CLI_INTERRUPT.store(false, Ordering::Relaxed);
        self.remove(base);
        self.check(status)
    }

    fn load_status(&mut self, text: &[u8], name: &CStr) -> c_int {
        unsafe {
            luaL_loadbufferx(
                self.0,
                text.as_ptr().cast(),
                text.len(),
                name.as_ptr(),
                c"t".as_ptr(),
            )
        }
    }

    fn load_text(&mut self, text: &[u8], name: &CStr) -> Result<()> {
        let status = self.load_status(text, name);
        self.check(status)
    }

    fn load_file(&mut self, name: Option<&CStr>) -> Result<()> {
        let file = name.map_or(ptr::null(), CStr::as_ptr);
        self.check(unsafe { luaL_loadfilex(self.0, file, c"bt".as_ptr()) })
    }

    fn init(&mut self, args: &[CString], opt: &Options<'_>) -> Result<()> {
        if opt.ignore_env {
            unsafe { lua_pushboolean(self.0, 1) };
            self.check(unsafe { rs_setfield(self.0, REGISTRY, c"LUA_NOENV".as_ptr()) })?;
        }
        self.check(unsafe { rs_luaL_openselectedlibs(self.0, !0, 0) })?;
        let base = opt.script.unwrap_or(0);
        self.check(unsafe {
            rs_createtable(
                self.0,
                (args.len() - base - 1) as c_int,
                (base + 1) as c_int,
            )
        })?;
        for (i, arg) in args.iter().enumerate() {
            self.push(arg.as_bytes())?;
            self.check(unsafe { rs_rawseti(self.0, -2, i as i64 - base as i64) })?;
        }
        self.check(unsafe { rs_setfield(self.0, 0, c"arg".as_ptr()) })?;
        unsafe {
            lua_gc(self.0, 1); // restart
            lua_gc(self.0, 7); // request generational mode when available
        }
        if !opt.ignore_env {
            for (name, chunk) in [
                ("LUA_INIT_5_5", c"=LUA_INIT_5_5"),
                ("LUA_INIT", c"=LUA_INIT"),
            ] {
                if let Some(value) = env::var_os(name) {
                    if let Some(file) = value.as_encoded_bytes().strip_prefix(b"@") {
                        self.load_file(Some(&CString::new(file).unwrap()))?;
                    } else {
                        self.load_text(value.as_encoded_bytes(), chunk)?;
                    }
                    self.call(0, 0)?;
                    break;
                }
            }
        }
        Ok(())
    }

    fn action(&mut self, action: &Action<'_>) -> Result<()> {
        match action {
            Action::Eval(code) => {
                self.load_text(code, c"=(command line)")?;
                self.call(0, 0)
            }
            Action::Require(spec) => {
                let (name, module) = if let Some(i) = spec.iter().position(|&b| b == b'=') {
                    (&spec[..i], &spec[i + 1..])
                } else {
                    (spec.split(|&b| b == b'-').next().unwrap(), *spec)
                };
                self.global(c"require")?;
                self.push(module)?;
                self.call(1, 1)?;
                self.check(unsafe { rs_setfield(self.0, 0, CString::new(name).unwrap().as_ptr()) })
            }
            Action::Warnings => {
                unsafe { lua_warning(self.0, c"@on".as_ptr(), 0) };
                Ok(())
            }
        }
    }

    fn script(&mut self, file: Option<&CStr>) -> Result<()> {
        self.load_file(file)?;
        // Earlier -e chunks may have changed arg, including its length.
        if self.global(c"arg")? != TABLE {
            return Err(b"'arg' is not a table".to_vec());
        }
        self.check(unsafe { rs_len(self.0, -1) })?;
        let mut ok = 0;
        // lua.c narrows luaL_len to int before checking the stack.
        let n = unsafe { lua_tointegerx(self.0, -1, &mut ok) } as c_int;
        if ok == 0 {
            return Err(b"object length is not an integer".to_vec());
        }
        self.pop(1);
        // Never pass a negative argument count to pcall or overflow n + 3.
        if !(0..=c_int::MAX - 3).contains(&n) || unsafe { lua_checkstack(self.0, n + 3) } == 0 {
            return Err(b"stack overflow (too many arguments to script)".to_vec());
        }
        for i in 1..=n {
            unsafe { lua_rawgeti(self.0, -i, i64::from(i)) };
        }
        self.remove(-n - 1);
        self.call(n, MULTRET)
    }

    fn read_line(&mut self, reader: &Readline, first: bool) -> Result<Option<Vec<u8>>> {
        let key = if first { c"_PROMPT" } else { c"_PROMPT2" };
        let nil = self.global(key)? == 0;
        let prompt = if nil {
            if first { c"> " } else { c">> " }
        } else {
            let mut p = ptr::null();
            self.check(unsafe { rs_l_tolstring(self.0, -1, ptr::null_mut(), &mut p) })?;
            self.remove(-2);
            unsafe { CStr::from_ptr(p) }
        };
        // Keep the converted prompt rooted until input returns.
        let line = reader.line(prompt);
        self.pop(1);
        line
    }

    fn multiline(&mut self, reader: &Readline, line: &mut Vec<u8>) -> Result<c_int> {
        let mut start = line.as_slice();
        while let [b' ' | b'\t', rest @ ..] = start {
            start = rest;
        }
        if start.starts_with(b"local") && matches!(start.get(5), None | Some(b' ' | b'\t')) {
            message(
                None,
                b"warning: locals do not survive across lines in interactive mode",
            );
        }
        loop {
            let status = self.load_status(line, c"=stdin");
            if status != ERR_SYNTAX || !self.string(-1).is_some_and(|s| s.ends_with(b"<eof>")) {
                return Ok(status);
            }
            // _PROMPT2 can inspect both the source and the error with
            // debug.getlocal, and can even change the pending source.
            let Some(more) = self.read_line(reader, false)? else {
                return Ok(status);
            };
            self.push(&more)?;
            self.remove(-2); // discard the previous syntax error
            self.push(b"\n")?;
            unsafe { lua_rotate(self.0, -2, 1) };
            self.check(unsafe { rs_concat(self.0, 3) })?;
            *line = self
                .string(1)
                .ok_or_else(|| b"continuation is not a string".to_vec())?;
        }
    }

    fn interactive_chunk(&mut self, reader: &Readline, mut line: Vec<u8>) -> Result<()> {
        self.push(&line)?;
        let expression = [b"return ", &line[..], b";"].concat();
        self.push(&expression)?;
        let mut status = self.load_status(&expression, c"=stdin");
        if status == 0 {
            self.remove(-2); // keep the original line and compiled function
        } else {
            self.pop(2); // discard the expression and its diagnostic
            status = self.multiline(reader, &mut line)?;
        }
        // A line changed via debug.setlocal may now contain embedded NULs.
        reader.save(line.split(|&b| b == 0).next().unwrap_or_default());
        self.remove(1);
        if let Err(error) = self.check(status).and_then(|_| self.call(0, MULTRET)) {
            message(None, &error);
            return Ok(());
        }
        let n = unsafe { lua_gettop(self.0) };
        if n > 0 {
            if unsafe { lua_checkstack(self.0, 20) } == 0 {
                return Err(b"stack overflow (too many results to print)".to_vec());
            }
            self.global(c"print")?;
            unsafe { lua_rotate(self.0, 1, 1) };
            // Printing has its own unadorned error report and must not stop
            // the REPL, including when print throws a non-string object.
            if unsafe { lua_pcallk(self.0, n, 0, 0, 0, None) } != 0 {
                let e = self.string(-1).unwrap_or_else(|| b"(null)".to_vec());
                let e = e.split(|&b| b == 0).next().unwrap_or_default();
                message(None, &[b"error calling 'print' (", e, b")"].concat());
            }
        }
        Ok(())
    }

    fn repl(&mut self, ignore_env: bool) -> Result<()> {
        let reader = Readline::load(self.0, ignore_env);
        loop {
            unsafe { lua_settop(self.0, 0) };
            let Some(line) = self.read_line(&reader, true)? else {
                break;
            };
            self.interactive_chunk(&reader, line)?;
        }
        output(b"\n")
    }
}

fn run(state: &mut State, args: &[CString], in_repl: &mut bool) -> Result<()> {
    let opt = options(args)?;
    if opt.version {
        output(VERSION)?;
    }
    state.init(args, &opt)?;
    unsafe { lua_warning(state.0, c"@off".as_ptr(), 0) };
    for action in &opt.actions {
        state.action(action)?;
    }
    if let Some(i) = opt.script {
        let stdin = args[i].as_bytes() == b"-" && args[i - 1].as_bytes() != b"--";
        state.script((!stdin).then_some(&args[i]))?;
    }
    *in_repl = opt.interactive;
    if !opt.interactive
        && opt.script.is_none()
        && !opt.version
        && !opt.actions.iter().any(|a| matches!(a, Action::Eval(_)))
    {
        if io::stdin().is_terminal() {
            output(VERSION)?;
            *in_repl = true;
        } else if let Err(error) = state.load_file(None).and_then(|_| state.call(0, 0)) {
            // Lua 5.5.1 reports an implicit stdin failure but returns success.
            // An explicit '-' is a script, and propagates the error instead.
            message(Some(program(args)), &error);
        }
    }
    if *in_repl {
        state.repl(opt.ignore_env)?;
    }
    Ok(())
}

// Read the process arguments once. The protected callback need not dereference
// the light userdata, even if a debug hook changes its visible arguments.
static ARGS: LazyLock<Vec<CString>> = LazyLock::new(|| {
    let mut args: Vec<_> = env::args_os()
        .map(|s| CString::new(s.as_encoded_bytes()).unwrap())
        .collect();
    if args.is_empty() {
        args.push(c"lua".into());
    }
    args
});

// Execute the interpreter body in a protected C-function frame, just as
// a host embedding Lua would. This frame is visible to debug.getinfo and
// supplies the final C frame in both ordinary and interactive tracebacks.
unsafe extern "C" fn pmain(l: Lua) -> c_int {
    // The outer invocation owns and closes the state.
    let mut state = std::mem::ManuallyDrop::new(State(l));
    let mut in_repl = false;
    if let Err(error) = run(&mut state, &ARGS, &mut in_repl) {
        message((!in_repl).then(|| program(&ARGS)), &error);
        return 0;
    }
    unsafe { lua_pushboolean(l, 1) };
    1
}

fn launch() -> Result<bool> {
    let mut argv: Vec<_> = ARGS
        .iter()
        .map(|arg| arg.as_ptr())
        .chain([ptr::null()])
        .collect();
    let mut state = State::new()?;
    state.check(unsafe { rs_pushcclosure(state.0, pmain, 0) })?;
    unsafe {
        lua_pushinteger(state.0, ARGS.len() as i64);
        lua_pushlightuserdata(state.0, argv.as_mut_ptr().cast());
    }
    state.check(unsafe { lua_pcallk(state.0, 2, 1, 0, 0, None) })?;
    Ok(unsafe { lua_toboolean(state.0, -1) } != 0)
}

fn main() -> ExitCode {
    let status = match launch() {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(error) => {
            message(Some(program(&ARGS)), &error);
            ExitCode::FAILURE
        }
    };
    #[cfg(feature = "vm-profile")]
    rs_lua::profile::report();
    status
}

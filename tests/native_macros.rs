#![cfg(feature = "rust-macros")]
use rs_lua::rust_api::*;

#[lua_module]
mod mymath {
    fn helper(n: i64) -> i64 {
        n.wrapping_add(1)
    }

    #[lua_function]
    fn add(a: i64, b: i64) -> i64 {
        a.wrapping_add(b)
    }

    #[lua_constant]
    const VERSION: &str = "1.0";

    #[lua_function(name = "first.and.next")]
    pub(super) fn pair(n: i64) -> (i64, i64) {
        (n, helper(n))
    }

    #[cfg(any())]
    #[lua_function]
    fn missing_before() {
        compile_error!("unused");
    }

    #[lua_function]
    #[cfg(any())]
    fn missing_after() {
        compile_error!("unused");
    }
}

#[lua_module(name = "versioned.v2", crate = rs_lua)]
pub(crate) mod release {
    #[lua_constant(name = "BUILD")]
    pub const VERSION: i64 = 2;
    #[lua_function]
    pub fn r#type() -> &'static str {
        "release"
    }
    #[lua_function]
    fn __exports() -> bool {
        true
    }
}

#[lua_module(name = "broken")]
mod repeated {
    #[lua_function]
    fn dup() -> i64 {
        0
    }
    #[lua_constant(name = "dup")]
    const VALUE: bool = true;
}

#[test]
fn proposal_factory_and_manual_builder_have_the_same_contract() -> Result<()> {
    let mut lua = Lua::new()?;
    lua.register_module(mymath::module)?;
    lua.register_module(|cx| {
        cx.module("manual")?
            .function("add", |a: i64, b: i64| a.wrapping_add(b))?
            .constant("VERSION", "1.0")?
            .register()
    })?;
    lua.exec(
        r#"
        local a,b=require('mymath'),require('manual')
        assert(a == require('mymath') and a.VERSION == b.VERSION)
        assert(a.add(20,22) == 42 and a.add(math.maxinteger,1) == b.add(math.maxinteger,1))
        local x,y=a['first.and.next'](41)
        assert(x==41 and y==42 and a.helper==nil)
        assert(a.missing_before==nil and a.missing_after==nil)
        local ok,e=pcall(a.add,1,'2')
        assert(not ok and e:match('mymath%.add') and e:match('argument #2'))
    "#,
    )?;
    assert_eq!(
        lua.register_module(mymath::module).unwrap_err().kind(),
        ErrorKind::Duplicate
    );
    assert_eq!(mymath::pair(9), (9, 10));
    Ok(())
}

#[test]
fn aliases_and_registration_from_a_native_callback() -> Result<()> {
    let mut lua = Lua::new()?;
    let install = lua.create_function(|cx, ()| cx.register_module(release::module))?;
    lua.eval_with::<()>(
        r#"
        local install=...
        install()
        local m=require('versioned.v2')
        assert(m.BUILD==2 and m.VERSION==nil and m.type()=='release' and m.__exports())
        assert(not pcall(install))
        assert(require('versioned.v2')==m)
    "#,
        install,
    )?;
    Ok(())
}

#[test]
fn failure_never_publishes_a_partial_loader() -> Result<()> {
    let mut lua = Lua::new()?;
    assert_eq!(
        lua.register_module(repeated::module).unwrap_err().kind(),
        ErrorKind::Duplicate
    );
    lua.exec("assert(package.loaded.broken==nil and package.preload.broken==nil)")?;
    let mut no_package = Lua::with_libraries(Libraries::BASE)?;
    assert_eq!(
        no_package
            .register_module(mymath::module)
            .unwrap_err()
            .kind(),
        ErrorKind::MissingLibrary
    );
    Ok(())
}

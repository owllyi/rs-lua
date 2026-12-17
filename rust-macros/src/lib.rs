//! Compile-time sugar over rs_lua::rust_api::Module. Only inspect direct
//! attributes and the item headers they mark. rustc parses the actual items,
//! argument types, generics, bodies and return values.
#![forbid(unsafe_code)]

use proc_macro::{Delimiter, Group, TokenStream, TokenTree};

fn text(t: &TokenTree, expected: &str) -> bool {
    matches!(t, TokenTree::Ident(i) if i.to_string() == expected)
}
fn punct(t: &TokenTree, ch: char) -> bool {
    matches!(t, TokenTree::Punct(p) if p.as_char() == ch)
}
fn group(t: &TokenTree, d: Delimiter) -> Option<&Group> {
    match t {
        TokenTree::Group(g) if g.delimiter() == d => Some(g),
        _ => None,
    }
}
fn default_name(ident: &str) -> String {
    format!("{:?}", ident.strip_prefix("r#").unwrap_or(ident))
}

#[derive(Default)]
struct Options {
    name: Option<String>,
    alias: Option<String>,
}

impl Options {
    fn parse(input: TokenStream, module: bool) -> Result<Self, &'static str> {
        let mut out = Self::default();
        let mut tokens = input.into_iter();
        while let Some(key) = tokens.next() {
            let (Some(eq), Some(value)) = (tokens.next(), tokens.next()) else {
                return Err("expected name = \"...\" or crate = identifier");
            };
            if !punct(&eq, '=') {
                return Err("expected '=' in Lua attribute");
            }
            if text(&key, "name") && out.name.is_none() && matches!(value, TokenTree::Literal(_)) {
                out.name = Some(value.to_string());
            } else if module
                && text(&key, "crate")
                && out.alias.is_none()
                && matches!(value, TokenTree::Ident(_))
            {
                out.alias = Some(value.to_string());
            } else {
                return Err("invalid or repeated option in Lua attribute");
            }
            if tokens.next().is_some_and(|t| !punct(&t, ',')) {
                return Err("expected ',' between Lua attribute options");
            }
        }
        Ok(out)
    }
}

fn exports(body: TokenStream, module: &str, alias: &str) -> Result<TokenStream, &'static str> {
    let tokens: Vec<_> = body.into_iter().collect();
    let mut input = &tokens[..];
    let mut items = TokenStream::new();
    let mut steps = String::new();
    while !input.is_empty() {
        let mut marker = None;
        let mut cfg = String::new();
        while let [hash, attr, rest @ ..] = input
            && punct(hash, '#')
            && let Some(attr) = group(attr, Delimiter::Bracket)
        {
            let parts: Vec<_> = attr.stream().into_iter().collect();
            if let Some(first) = parts.first()
                && (text(first, "lua_function") || text(first, "lua_constant"))
            {
                if marker.is_some() {
                    return Err("an item may have only one Lua export attribute");
                }
                let opts = match &parts[1..] {
                    [] => Options::default(),
                    [args] if let Some(g) = group(args, Delimiter::Parenthesis) => {
                        Options::parse(g.stream(), false)?
                    }
                    _ => {
                        return Err(
                            "expected #[lua_function] or #[lua_constant] with optional name",
                        );
                    }
                };
                marker = Some((text(first, "lua_function"), opts));
            } else {
                if parts.first().is_some_and(|key| text(key, "cfg")) {
                    cfg.push_str(&format!("#[{attr}] ", attr = attr.stream()));
                }
                items.extend(input[..2].iter().cloned());
            }
            input = rest;
        }
        if let Some((function, opts)) = marker {
            let mut head = input;
            if let [vis, rest @ ..] = head
                && text(vis, "pub")
            {
                head = rest;
                if let [restriction, rest @ ..] = head
                    && group(restriction, Delimiter::Parenthesis).is_some()
                {
                    head = rest;
                }
            }
            let [keyword, TokenTree::Ident(ident), ..] = head else {
                return Err("Lua export needs a named function or constant");
            };
            let method = if function && text(keyword, "fn") {
                "function"
            } else if !function && text(keyword, "const") && ident.to_string() != "fn" {
                "constant"
            } else {
                return Err("#[lua_function] requires fn, #[lua_constant] requires const");
            };
            let key = opts
                .name
                .unwrap_or_else(|| default_name(&ident.to_string()));
            // Qualify exports so neither user-defined names nor imports can
            // shadow the generated builder or context.
            steps.push_str(&format!(
                "{cfg}let __exports=__exports.{method}({key},self::{ident})?;"
            ));
        }
        if let Some((first, rest)) = input.split_first() {
            items.extend([first.clone()]);
            input = rest;
        }
    }
    let registration = format!(
        r#"
        pub fn module(__cx:&mut ::{alias}::rust_api::Context<'_>) -> ::{alias}::rust_api::Result<()> {{
            let __exports=__cx.module({module})?;
            {steps}
            __exports.register()
        }}
    "#
    );
    items.extend(
        registration
            .parse::<TokenStream>()
            .map_err(|_| "cannot generate module registration")?,
    );
    Ok(items)
}

fn expand(args: TokenStream, item: TokenStream) -> Result<TokenStream, &'static str> {
    let opts = Options::parse(args, true)?;
    let mut tokens: Vec<_> = item.into_iter().collect();
    let [.., keyword, TokenTree::Ident(id), TokenTree::Group(body)] = &mut tokens[..] else {
        return Err("#[lua_module] requires an inline module");
    };
    if !text(keyword, "mod") || body.delimiter() != Delimiter::Brace {
        return Err("#[lua_module] requires an inline module");
    }
    let name = opts.name.unwrap_or_else(|| default_name(&id.to_string()));
    let alias = opts.alias.as_deref().unwrap_or("rs_lua");
    let mut replacement = Group::new(Delimiter::Brace, exports(body.stream(), &name, alias)?);
    replacement.set_span(body.span());
    *body = replacement;
    Ok(tokens.into_iter().collect())
}

/// Generate a module registration function from marked ordinary functions
/// and constants. The module retains unmarked helpers and visibility.
#[proc_macro_attribute]
pub fn lua_module(args: TokenStream, item: TokenStream) -> TokenStream {
    expand(args, item).unwrap_or_else(|msg| format!("compile_error!({msg:?});").parse().unwrap())
}

//! Attribute macros for the cinch bootstrap compiler.

use proc_macro::TokenStream;
use quote::quote;
use syn::{parse_macro_input, parse_quote, Data, DeriveInput, Fields, ItemFn};

/// Run the annotated function's body through
/// `crate::stack_growth::ensure_sufficient_stack`, so recursion through it
/// moves onto a fresh stack segment instead of overflowing when the current
/// one runs low. Put it on every function that can recurse once per level of
/// a source-shaped tree (terms, patterns, types, Core, IR).
///
/// The body becomes the body of a `move` closure: `return` and `?` keep their
/// meaning, and `const` and `unsafe` functions are refused because a closure
/// cannot carry either.
#[proc_macro_attribute]
pub fn grows_stack(attr: TokenStream, item: TokenStream) -> TokenStream {
    if !attr.is_empty() {
        return syn::Error::new(proc_macro2::Span::call_site(), "`grows_stack` takes no arguments")
            .to_compile_error()
            .into();
    }
    let mut function = parse_macro_input!(item as ItemFn);
    if let Some(token) = function.sig.constness {
        return syn::Error::new(token.span, "`grows_stack` cannot wrap a `const fn`")
            .to_compile_error()
            .into();
    }
    if let Some(token) = function.sig.unsafety {
        return syn::Error::new(token.span, "`grows_stack` cannot wrap an `unsafe fn`")
            .to_compile_error()
            .into();
    }
    if let Some(token) = function.sig.asyncness {
        return syn::Error::new(token.span, "`grows_stack` cannot wrap an `async fn`")
            .to_compile_error()
            .into();
    }
    let body = &function.block;
    function.block = parse_quote!({
        crate::stack_growth::ensure_sufficient_stack(move || #body)
    });
    quote!(#function).into()
}

/// `Clone`, as `#[derive(Clone)]` writes it, with each call running through
/// `crate::stack_growth::ensure_sufficient_stack`. The derived `Clone` of a
/// recursive type (a term whose children are `Box`ed terms) recurses once
/// per level of the value and overflows on deep generated code; this one
/// moves onto a fresh stack segment instead.
#[proc_macro_derive(StackClone)]
pub fn derive_stack_clone(item: TokenStream) -> TokenStream {
    let input = parse_macro_input!(item as DeriveInput);
    let name = &input.ident;
    let mut generics = input.generics.clone();
    for param in generics.type_params_mut() {
        param.bounds.push(parse_quote!(::core::clone::Clone));
    }
    let (impl_generics, type_generics, where_clause) = generics.split_for_impl();
    let body = match &input.data {
        Data::Struct(data) => {
            let (pattern, rebuilt) = clone_fields(quote!(#name), &data.fields);
            quote!(let #pattern = self; #rebuilt)
        }
        Data::Enum(data) => {
            let arms = data.variants.iter().map(|variant| {
                let ident = &variant.ident;
                let (pattern, rebuilt) = clone_fields(quote!(#name::#ident), &variant.fields);
                quote!(#pattern => #rebuilt,)
            });
            quote!(match self { #(#arms)* })
        }
        Data::Union(_) => {
            return syn::Error::new_spanned(name, "`StackClone` cannot derive for a union")
                .to_compile_error()
                .into();
        }
    };
    quote!(
        impl #impl_generics ::core::clone::Clone for #name #type_generics #where_clause {
            fn clone(&self) -> Self {
                crate::stack_growth::ensure_sufficient_stack(|| { #body })
            }
        }
    )
    .into()
}

/// Field-wise clone that wraps recursive (`enum`) clone bodies in
/// `crate::stack_growth::ensure_sufficient_stack`. Used where compiler AST
/// or IR nodes can nest deeply without overflowing the caller's stack.
fn clone_fields(
    path: proc_macro2::TokenStream,
    fields: &Fields,
) -> (proc_macro2::TokenStream, proc_macro2::TokenStream) {
    match fields {
        Fields::Named(named) => {
            let idents: Vec<_> = named.named.iter().map(|f| f.ident.clone().unwrap()).collect();
            (
                quote!(#path { #(#idents),* }),
                quote!(#path { #(#idents: ::core::clone::Clone::clone(#idents)),* }),
            )
        }
        Fields::Unnamed(unnamed) => {
            let idents: Vec<_> = (0..unnamed.unnamed.len())
                .map(|i| quote::format_ident!("field_{}", i))
                .collect();
            (
                quote!(#path ( #(#idents),* )),
                quote!(#path ( #(::core::clone::Clone::clone(#idents)),* )),
            )
        }
        Fields::Unit => (quote!(#path), quote!(#path)),
    }
}

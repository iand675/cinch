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

/// Binary snapshot encoding (`crate::snap::Snap`) for the checked base
/// library cache: every field in declaration order, an enum as its variant
/// index followed by that variant's fields. A field marked `#[snap(skip)]`
/// is not written and reads back as its `Default`; it is for diagnostic
/// state that cannot cross a process (a source `Location`, an `Instant`).
/// Enum bodies run through `crate::stack_growth::ensure_sufficient_stack`,
/// as `StackClone` does, because a deep term recurses once per level.
#[proc_macro_derive(Snap, attributes(snap))]
pub fn derive_snap(item: TokenStream) -> TokenStream {
    let input = parse_macro_input!(item as DeriveInput);
    let name = &input.ident;
    let mut generics = input.generics.clone();
    for param in generics.type_params_mut() {
        param.bounds.push(parse_quote!(crate::snap::Snap));
        param.bounds.push(parse_quote!('static));
    }
    let (impl_generics, type_generics, where_clause) = generics.split_for_impl();
    let (put, get) = match &input.data {
        Data::Struct(data) => {
            let (pattern, puts, rebuilt) = snap_fields(quote!(#name), &data.fields);
            (quote!(let #pattern = self; #puts), quote!(Ok(#rebuilt)))
        }
        Data::Enum(data) => {
            let mut put_arms = Vec::new();
            let mut get_arms = Vec::new();
            for (index, variant) in data.variants.iter().enumerate() {
                let ident = &variant.ident;
                let tag = index as u32;
                let (pattern, puts, rebuilt) = snap_fields(quote!(#name::#ident), &variant.fields);
                put_arms.push(quote!(#pattern => { w.tag(#tag); #puts }));
                get_arms.push(quote!(#tag => Ok(#rebuilt),));
            }
            (
                quote!(crate::stack_growth::ensure_sufficient_stack(|| match self { #(#put_arms)* })),
                quote!(crate::stack_growth::ensure_sufficient_stack(|| match r.tag()? {
                    #(#get_arms)*
                    other => Err(crate::snap::SnapError::tag(::core::stringify!(#name), other)),
                })),
            )
        }
        Data::Union(_) => {
            return syn::Error::new_spanned(name, "`Snap` cannot derive for a union")
                .to_compile_error()
                .into();
        }
    };
    quote!(
        impl #impl_generics crate::snap::Snap for #name #type_generics #where_clause {
            #[allow(unused_variables)]
            fn put(&self, w: &mut crate::snap::Writer) {
                #put
            }
            #[allow(unused_variables)]
            fn get(r: &mut crate::snap::Reader<'_>) -> crate::snap::SnapResult<Self> {
                #get
            }
        }
    )
    .into()
}

fn snap_skipped(field: &syn::Field) -> bool {
    field.attrs.iter().any(|attr| {
        attr.path().is_ident("snap")
            && attr
                .parse_args::<syn::Ident>()
                .is_ok_and(|ident| ident == "skip")
    })
}

/// A by-reference pattern over `path`'s fields, the statements that write
/// them, and the expression that reads `path` back.
fn snap_fields(
    path: proc_macro2::TokenStream,
    fields: &Fields,
) -> (proc_macro2::TokenStream, proc_macro2::TokenStream, proc_macro2::TokenStream) {
    let read = |field: &syn::Field| {
        if snap_skipped(field) {
            quote!(::core::default::Default::default())
        } else {
            quote!(crate::snap::Snap::get(r)?)
        }
    };
    match fields {
        Fields::Named(named) => {
            let idents: Vec<_> = named.named.iter().map(|f| f.ident.clone().unwrap()).collect();
            let puts = named.named.iter().zip(&idents).filter(|(f, _)| !snap_skipped(f)).map(
                |(_, ident)| quote!(crate::snap::Snap::put(#ident, w);),
            );
            let reads = named.named.iter().zip(&idents).map(|(f, ident)| {
                let value = read(f);
                quote!(#ident: #value)
            });
            (
                quote!(#path { #(#idents),* }),
                quote!(#(#puts)*),
                quote!(#path { #(#reads),* }),
            )
        }
        Fields::Unnamed(unnamed) => {
            let idents: Vec<_> = (0..unnamed.unnamed.len())
                .map(|i| quote::format_ident!("field_{}", i))
                .collect();
            let puts = unnamed.unnamed.iter().zip(&idents).filter(|(f, _)| !snap_skipped(f)).map(
                |(_, ident)| quote!(crate::snap::Snap::put(#ident, w);),
            );
            let reads = unnamed.unnamed.iter().map(read);
            (
                quote!(#path ( #(#idents),* )),
                quote!(#(#puts)*),
                quote!(#path ( #(#reads),* )),
            )
        }
        Fields::Unit => (quote!(#path), quote!(), quote!(#path)),
    }
}

/// A by-reference pattern binding every field of `path`, and the expression
/// that rebuilds `path` from clones of those bindings.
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

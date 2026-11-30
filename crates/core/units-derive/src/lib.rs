//! `#[derive(Units)]`: `som_base::units::Units` for a struct, field by field. A field is
//! taken unit by unit as its type says, or as its `#[units(…)]` attribute says:
//!
//! - `keep`: the same in every unit's part, and not taken in: what a session has once.
//! - `all`: whole in every unit's part, and taken in entry by entry: a map whose entries
//!   can't be told apart by unit, the same in each.
//! - `by_value`: a map whose entries are the unit's their value is: what a later unit says
//!   of an earlier unit's item, `(type, method name) → method`.
//! - `elements`: a map of lists a later unit adds to, each element the unit's it is.

use proc_macro::TokenStream;
use quote::quote;
use syn::{Data, DeriveInput, Fields, parse_macro_input};

#[proc_macro_derive(Units, attributes(units))]
pub fn derive_units(input: TokenStream) -> TokenStream {
    let input = parse_macro_input!(input as DeriveInput);
    let name = &input.ident;
    let (impl_generics, ty_generics, where_clause) = input.generics.split_for_impl();
    let Data::Struct(data) = &input.data else {
        return syn::Error::new_spanned(&input, "Units is derived for structs")
            .to_compile_error()
            .into();
    };
    let Fields::Named(fields) = &data.fields else {
        return syn::Error::new_spanned(&input, "Units is derived for structs with named fields")
            .to_compile_error()
            .into();
    };
    let mut parts = Vec::new();
    let mut absorbs = Vec::new();
    for field in &fields.named {
        let f = field.ident.as_ref().expect("a named field");
        let mut how = None;
        for attr in field.attrs.iter().filter(|a| a.path().is_ident("units")) {
            let parsed = attr.parse_nested_meta(|meta| {
                how = meta.path.get_ident().map(|i| i.to_string());
                Ok(())
            });
            if let Err(error) = parsed {
                return error.to_compile_error().into();
            }
        }
        let (part, absorb) = match how.as_deref() {
            None => (
                quote! { #f: som_base::units::Units::part(&self.#f, unit) },
                quote! { som_base::units::Units::absorb(&mut self.#f, other.#f); },
            ),
            Some("keep") => (quote! { #f: self.#f.clone() }, quote! {}),
            Some("all") => (
                quote! { #f: self.#f.clone() },
                quote! { som_base::units::absorb_all(&mut self.#f, other.#f); },
            ),
            Some("by_value") => (
                quote! { #f: som_base::units::part_by_value(&self.#f, unit) },
                quote! { som_base::units::absorb_all(&mut self.#f, other.#f); },
            ),
            Some("elements") => (
                quote! { #f: som_base::units::part_elements(&self.#f, unit) },
                quote! { som_base::units::absorb_elements(&mut self.#f, other.#f); },
            ),
            Some(other) => {
                return syn::Error::new_spanned(field, format!("no `#[units({other})]`"))
                    .to_compile_error()
                    .into();
            }
        };
        parts.push(part);
        absorbs.push(absorb);
    }
    quote! {
        impl #impl_generics som_base::units::Units for #name #ty_generics #where_clause {
            fn part(&self, unit: som_base::UnitId) -> Self {
                Self { #(#parts),* }
            }
            fn absorb(&mut self, other: Self) {
                #(#absorbs)*
            }
        }
    }
    .into()
}

//! The product name a binary built on the app launches with: it replaces the
//! `-brand-name` term every catalog string names the app through (#2958).

use fluent_bundle::FluentResource;

use crate::I18n;
use crate::bundle::Bundle;

/// The term's id as Fluent keeps it, without the leading `-`.
const TERM_ID: &str = "brand-name";

/// `-brand-name` defined as the text `name`, in a Fluent string literal so
/// no character of the name is read as syntax. Control characters (a
/// newline cannot sit in a literal) are dropped.
fn override_source(name: &str) -> String {
    let mut literal = String::with_capacity(name.len());
    for c in name.chars().filter(|c| !c.is_control()) {
        if matches!(c, '\\' | '"') {
            literal.push('\\');
        }
        literal.push(c);
    }
    format!("-{TERM_ID} = {{ \"{literal}\" }}\n")
}

/// Replace the term in `bundle`; a name that does not parse leaves the
/// built-in one in force.
fn replace_term(bundle: &mut Bundle, name: &str) {
    match FluentResource::try_new(override_source(name)) {
        Ok(resource) => bundle.add_resource_overriding(std::sync::Arc::new(resource)),
        Err((_, errors)) => log::error!("The product name does not parse: {errors:?}"),
    }
}

impl I18n {
    /// This instance with `-brand-name` defined as `name`, in the active
    /// locale and in the en-US fallback. Unlike an extension's messages,
    /// which cannot define the term, this one replaces the built-in
    /// definition: only the launch call sets it.
    #[must_use]
    pub fn with_brand_name(mut self, name: &str) -> Self {
        replace_term(self.primary_mut(), name);
        replace_term(self.fallback_mut(), name);
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_name_is_escaped_into_a_string_literal() {
        assert_eq!(
            override_source("Acme \"EDA\" \\ x\n"),
            "-brand-name = { \"Acme \\\"EDA\\\" \\\\ x\" }\n"
        );
    }
}

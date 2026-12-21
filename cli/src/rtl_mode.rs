//! Open and closed RTL. Closed RTL is published and measured, but nobody can download it.

use crate::types::RegistryPackage;

/// SPDX identifiers of the licenses that let a package be open. The server has the same list.
/// Solderpad 2.0 is an exception to Apache-2.0 in SPDX, not a license of its own.
pub const OPEN_LICENSES: [&str; 25] = [
    "Apache-2.0",
    "MIT",
    "BSD-2-Clause",
    "BSD-3-Clause",
    "ISC",
    "MPL-2.0",
    "CC0-1.0",
    "Unlicense",
    "GPL-2.0",
    "GPL-2.0-only",
    "GPL-2.0-or-later",
    "GPL-3.0",
    "GPL-3.0-only",
    "GPL-3.0-or-later",
    "LGPL-2.1",
    "LGPL-2.1-only",
    "LGPL-2.1-or-later",
    "LGPL-3.0",
    "LGPL-3.0-only",
    "LGPL-3.0-or-later",
    "CERN-OHL-P-2.0",
    "CERN-OHL-W-2.0",
    "CERN-OHL-S-2.0",
    "SHL-0.51",
    "Apache-2.0 WITH SHL-2.0",
];

pub fn is_open_license(license: &str) -> bool {
    OPEN_LICENSES
        .iter()
        .any(|id| id.eq_ignore_ascii_case(license.trim()))
}

/// An email address or an https page.
pub fn is_contact(contact: &str) -> bool {
    let text = contact.trim();
    if text.contains(char::is_whitespace) || text.contains(['<', '>', '"']) {
        return false;
    }
    match text.strip_prefix("https://") {
        Some(rest) => rest.len() >= 4,
        None => text.split_once('@').is_some_and(|(user, host)| {
            !user.is_empty()
                && !host.contains('@')
                && host
                    .rsplit_once('.')
                    .is_some_and(|(name, end)| !name.is_empty() && end.len() >= 2)
        }),
    }
}

/// The rule of the manifest, the same as on the server.
pub fn check(license: Option<&str>, rtl: Option<&str>, contact: Option<&str>) -> Result<(), String> {
    match rtl {
        Some("closed") => {
            if contact.is_some_and(is_contact) {
                Ok(())
            } else {
                Err("closed RTL needs manifest.contact: an email or an https page for licensing. It is public".into())
            }
        }
        None | Some("open") => match license {
            Some(id) if !id.trim().is_empty() && !is_open_license(id) => Err(format!(
                "the license {id} is not on the open list: declare \"rtl\": \"closed\" in manifest.json, or use one of {}",
                OPEN_LICENSES.join(", ")
            )),
            _ => Ok(()),
        },
        Some(other) => Err(format!(
            "manifest.rtl must be \"open\" or \"closed\", not \"{other}\""
        )),
    }
}

/// Why a package of the registry cannot be installed.
pub fn not_distributed(pkg: &RegistryPackage) -> String {
    let mut text = format!(
        "{slug} has closed RTL. Its package is not distributed: the extension runs only on the server.\n  \
         Try it on your C:   xsil try --extension {slug} your.c\n  \
         Put it in a core:   https://extensilica.com/build?ext={slug}",
        slug = pkg.slug
    );
    if let Some(contact) = pkg.licensing_contact.as_deref() {
        text.push_str(&format!("\n  Licensing:          {contact}"));
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_license_off_the_list_needs_closed_and_closed_needs_a_contact() {
        for id in ["Apache-2.0", "CERN-OHL-S-2.0", "SHL-0.51", "Apache-2.0 WITH SHL-2.0"] {
            assert!(check(Some(id), None, None).is_ok(), "{id}");
        }
        assert!(check(Some("Proprietary"), None, None).is_err());
        assert!(check(Some("SHL-2.0"), Some("open"), None).is_err());
        assert!(check(Some("Proprietary"), Some("closed"), None).is_err());
        assert!(check(Some("Proprietary"), Some("closed"), Some("someone")).is_err());
        assert!(check(Some("Proprietary"), Some("closed"), Some("sales@example.org")).is_ok());
        assert!(check(Some("Proprietary"), Some("closed"), Some("https://example.org/ip")).is_ok());
        assert!(check(Some("MIT"), Some("secret"), None).is_err());
    }

    #[test]
    fn a_closed_package_of_the_registry_explains_itself() {
        let raw = r#"{"id":1,"name":"X","slug":"x","description":"","author":"ada","rtl":"closed",
            "licensingContact":"sales@example.org","versions":[{"version":"0.1.0","xsilUrl":"closed-rtl:not-distributed"}]}"#;
        let pkg: RegistryPackage = serde_json::from_str(raw).unwrap();
        assert!(pkg.versions[0].download_url().is_none());
        let text = not_distributed(&pkg);
        assert!(text.contains("runs only on the server") && text.contains("sales@example.org"));
    }
}

//! The CleanNet engine: the filtering proxy, certificates, DNS, filter
//! lists and operating-system integration. Front ends (the desktop window)
//! are separate binaries that call into this library.

pub mod blocker;
pub mod certs;
pub mod cosmetic;
pub mod dns;
pub mod filters;
pub mod listfmt;
pub mod page;
pub mod paths;
pub mod redirects;
pub mod system;
pub mod userscripts;

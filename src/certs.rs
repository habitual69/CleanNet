// Local Root CA, per-host leaf certificate generation, and OS trust-store
// integration for CleanNet's AdGuard-style HTTPS filtering.

use crate::paths;
use rcgen::{
    BasicConstraints, Certificate, CertificateParams, DnType, ExtendedKeyUsagePurpose, IsCa,
    KeyPair, KeyUsagePurpose, SerialNumber,
};
use ring::digest;
use rustls::crypto::ring::sign::any_supported_type;
use rustls::sign::CertifiedKey;
use rustls_pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer};
use serde::Serialize;
use std::collections::{HashMap, VecDeque};
#[cfg(all(unix, not(target_os = "macos")))]
use std::path::Path;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock};
use time::{Duration, OffsetDateTime};

const CA_COMMON_NAME: &str = "CleanNet Personal CA";
const CA_ORG_NAME: &str = "CleanNet";
const LEAF_CACHE_LIMIT: usize = 512;

#[derive(Clone, Serialize)]
pub struct CaInfo {
    pub exists: bool,
    pub installed: bool,
    pub subject: String,
    pub fingerprint: String,
    pub pem_path: String,
    pub cer_path: String,
    pub install_note: String,
}

struct CaBundle {
    ca_cert: Certificate,
    ca_key: KeyPair,
    ca_der: CertificateDer<'static>,
    leaf_key: KeyPair,
    leaf_signing_key: Arc<dyn rustls::sign::SigningKey>,
    sha1_hex: String,
    sha256_colon: String,
}

struct LeafCache {
    order: VecDeque<String>,
    map: HashMap<String, Arc<CertifiedKey>>,
}

impl LeafCache {
    fn new() -> Self {
        Self {
            order: VecDeque::new(),
            map: HashMap::new(),
        }
    }

    fn get(&self, host: &str) -> Option<Arc<CertifiedKey>> {
        self.map.get(host).cloned()
    }

    fn insert(&mut self, host: String, cert: Arc<CertifiedKey>) {
        if self.map.contains_key(&host) {
            self.map.insert(host, cert);
            return;
        }
        if self.order.len() >= LEAF_CACHE_LIMIT {
            if let Some(oldest) = self.order.pop_front() {
                self.map.remove(&oldest);
            }
        }
        self.order.push_back(host.clone());
        self.map.insert(host, cert);
    }

    fn clear(&mut self) {
        self.order.clear();
        self.map.clear();
    }
}

static CA_STATE: OnceLock<Mutex<Option<Arc<CaBundle>>>> = OnceLock::new();
static LEAF_CACHE: OnceLock<Mutex<LeafCache>> = OnceLock::new();
static TRUST_CACHE: OnceLock<Mutex<Option<(u64, bool)>>> = OnceLock::new();

fn certs_dir() -> PathBuf {
    paths::data_dir().join("certs")
}

pub fn ca_pem_path() -> PathBuf {
    certs_dir().join("cleannet-ca.crt")
}

pub fn ca_cer_path() -> PathBuf {
    certs_dir().join("cleannet-ca.cer")
}

fn ca_key_path() -> PathBuf {
    certs_dir().join("cleannet-ca.key")
}

pub fn certs_folder() -> PathBuf {
    certs_dir()
}

fn ca_params() -> CertificateParams {
    let mut params = CertificateParams::new(Vec::new()).unwrap_or_default();
    params.is_ca = IsCa::Ca(BasicConstraints::Unconstrained);
    params
        .distinguished_name
        .push(DnType::CommonName, CA_COMMON_NAME);
    params
        .distinguished_name
        .push(DnType::OrganizationName, CA_ORG_NAME);
    params.key_usages.push(KeyUsagePurpose::DigitalSignature);
    params.key_usages.push(KeyUsagePurpose::KeyCertSign);
    params.key_usages.push(KeyUsagePurpose::CrlSign);
    let now = OffsetDateTime::now_utc();
    params.not_before = now - Duration::days(1);
    params.not_after = now + Duration::days(3650);
    let mut serial = [0u8; 16];
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(1);
    serial.copy_from_slice(&nanos.to_be_bytes());
    serial[0] &= 0x7f;
    serial[0] |= 0x01;
    params.serial_number = Some(SerialNumber::from_slice(&serial));
    params
}

fn format_hex_upper(bytes: &[u8], sep: &str) -> String {
    bytes
        .iter()
        .map(|b| format!("{b:02X}"))
        .collect::<Vec<_>>()
        .join(sep)
}

pub fn install_tls_provider() {
    #[allow(deprecated)]
    let _ = rustls::crypto::ring::default_provider().install_default();
}

fn der_from_pem(pem_text: &str) -> Option<CertificateDer<'static>> {
    let mut reader = std::io::Cursor::new(pem_text.as_bytes());
    let cert = rustls_pemfile::certs(&mut reader)
        .filter_map(Result::ok)
        .next();
    cert
}

fn make_bundle(
    ca_cert: Certificate,
    ca_key: KeyPair,
    ca_der: CertificateDer<'static>,
) -> Result<Arc<CaBundle>, String> {
    let leaf_key =
        KeyPair::generate().map_err(|e| format!("could not generate leaf key: {e}"))?;
    let leaf_der_key = PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(leaf_key.serialize_der()));
    let leaf_signing_key =
        any_supported_type(&leaf_der_key).map_err(|e| format!("signing key error: {e}"))?;
    let sha1 = digest::digest(&digest::SHA1_FOR_LEGACY_USE_ONLY, ca_der.as_ref());
    let sha256 = digest::digest(&digest::SHA256, ca_der.as_ref());
    Ok(Arc::new(CaBundle {
        ca_cert,
        ca_key,
        ca_der,
        leaf_key,
        leaf_signing_key,
        sha1_hex: format_hex_upper(sha1.as_ref(), ""),
        sha256_colon: format_hex_upper(sha256.as_ref(), ":"),
    }))
}

fn write_ca_files(pem: &str, der: &[u8], key_pem: &str) -> Result<(), String> {
    let dir = certs_dir();
    std::fs::create_dir_all(&dir).map_err(|e| format!("could not create certs folder: {e}"))?;
    std::fs::write(ca_pem_path(), pem).map_err(|e| format!("could not write CA cert: {e}"))?;
    std::fs::write(ca_cer_path(), der).map_err(|e| format!("could not write CA DER cert: {e}"))?;
    let key_path = ca_key_path();
    std::fs::write(&key_path, key_pem).map_err(|e| format!("could not write CA key: {e}"))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&key_path, std::fs::Permissions::from_mode(0o600));
    }
    Ok(())
}

fn load_or_create_ca_inner(force_new: bool) -> Result<Arc<CaBundle>, String> {
    let pem_path = ca_pem_path();
    let key_path = ca_key_path();
    if !force_new && pem_path.is_file() && key_path.is_file() {
        if let (Ok(cert_pem), Ok(key_pem)) = (
            std::fs::read_to_string(&pem_path),
            std::fs::read_to_string(&key_path),
        ) {
            if let (Some(ca_der), Ok(ca_key)) = (der_from_pem(&cert_pem), KeyPair::from_pem(&key_pem))
            {
                // Reconstruct an issuer shell matching our persistent CA DN and key.
                // `rcgen::CertificateParams::signed_by` uses the issuer's DN,
                // key_identifier_method, key_usages, and ca_key.
                let ca_cert = ca_params()
                    .self_signed(&ca_key)
                    .map_err(|e| format!("could not reload CA issuer: {e}"))?;
                if !ca_cer_path().is_file() {
                    let _ = std::fs::write(ca_cer_path(), ca_der.as_ref());
                }
                return make_bundle(ca_cert, ca_key, ca_der);
            }
        }
    }

    let ca_key = KeyPair::generate().map_err(|e| format!("could not generate CA key: {e}"))?;
    let params = ca_params();
    let ca_cert = params
        .self_signed(&ca_key)
        .map_err(|e| format!("could not self-sign CA: {e}"))?;
    let pem = ca_cert.pem();
    let der = ca_cert.der().to_vec();
    let key_pem = ca_key.serialize_pem();
    write_ca_files(&pem, &der, &key_pem)?;
    make_bundle(ca_cert, ca_key, CertificateDer::from(der))
}

fn ca_bundle() -> Result<Arc<CaBundle>, String> {
    let cell = CA_STATE.get_or_init(|| Mutex::new(None));
    let mut guard = cell.lock().map_err(|_| "CA lock poisoned".to_string())?;
    if let Some(bundle) = guard.as_ref() {
        return Ok(Arc::clone(bundle));
    }
    let bundle = load_or_create_ca_inner(false)?;
    *guard = Some(Arc::clone(&bundle));
    Ok(bundle)
}

fn invalidate_trust_cache() {
    crate::blocker::forget_cert_refusals();
    if let Ok(mut guard) = TRUST_CACHE.get_or_init(|| Mutex::new(None)).lock() {
        *guard = None;
    }
}

pub fn leaf_certified_key(host: &str) -> Result<Arc<CertifiedKey>, String> {
    let clean = host.trim().trim_end_matches('.').to_ascii_lowercase();
    if clean.is_empty() {
        return Err("empty host for leaf certificate".to_string());
    }
    let cache = LEAF_CACHE.get_or_init(|| Mutex::new(LeafCache::new()));
    if let Ok(guard) = cache.lock() {
        if let Some(hit) = guard.get(&clean) {
            return Ok(hit);
        }
    }

    let bundle = ca_bundle()?;
    let mut params = CertificateParams::new(vec![clean.clone()])
        .map_err(|e| format!("invalid host SAN {clean}: {e}"))?;
    params.distinguished_name.push(DnType::CommonName, &clean);
    params.use_authority_key_identifier_extension = true;
    params.key_usages.push(KeyUsagePurpose::DigitalSignature);
    params.key_usages.push(KeyUsagePurpose::KeyEncipherment);
    params
        .extended_key_usages
        .push(ExtendedKeyUsagePurpose::ServerAuth);
    let now = OffsetDateTime::now_utc();
    params.not_before = now - Duration::days(1);
    params.not_after = now + Duration::days(90);

    let leaf_cert = params
        .signed_by(&bundle.leaf_key, &bundle.ca_cert, &bundle.ca_key)
        .map_err(|e| format!("could not sign leaf certificate for {clean}: {e}"))?;
    let leaf_der = CertificateDer::from(leaf_cert.der().to_vec());
    let ck = Arc::new(CertifiedKey::new(
        vec![leaf_der, bundle.ca_der.clone()],
        Arc::clone(&bundle.leaf_signing_key),
    ));
    if let Ok(mut guard) = cache.lock() {
        guard.insert(clean, Arc::clone(&ck));
    }
    Ok(ck)
}

#[cfg(windows)]
fn certutil_exe() -> PathBuf {
    if let Some(root) = std::env::var_os("SystemRoot") {
        let p = PathBuf::from(root).join("System32").join("certutil.exe");
        if p.is_file() {
            return p;
        }
    }
    PathBuf::from("certutil.exe")
}

#[cfg(windows)]
fn run_certutil(args: &[&str]) -> Result<std::process::Output, String> {
    crate::system::background_command(certutil_exe())
        .args(args)
        .output()
        .map_err(|e| format!("could not run certutil.exe: {e}"))
}

fn check_ca_installed(bundle: &CaBundle) -> bool {
    #[cfg(windows)]
    {
        if let Ok(out) = run_certutil(&["-user", "-verifystore", "Root", &bundle.sha1_hex]) {
            return out.status.success();
        }
        false
    }
    #[cfg(target_os = "macos")]
    {
        let _ = bundle;
        let pem = ca_pem_path();
        if !pem.is_file() {
            return false;
        }
        let found = std::process::Command::new("security")
            .args(["find-certificate", "-c", CA_COMMON_NAME])
            .output()
            .map(|o| o.status.success())
            .unwrap_or(false);
        if !found {
            return false;
        }
        std::process::Command::new("security")
            .args(["verify-cert", "-c"])
            .arg(&pem)
            .output()
            .map(|o| o.status.success())
            .unwrap_or(false)
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let _ = bundle;
        if let Some(home) = std::env::var_os("HOME") {
            let nssdb = PathBuf::from(home).join(".pki").join("nssdb");
            if nssdb.is_dir() {
                if let Ok(out) = std::process::Command::new("certutil")
                    .arg("-d")
                    .arg(format!("sql:{}", nssdb.display()))
                    .args(["-L", "-n", CA_COMMON_NAME])
                    .output()
                {
                    if out.status.success() {
                        return true;
                    }
                }
            }
        }
        Path::new("/usr/local/share/ca-certificates/cleannet-ca.crt").is_file()
            || Path::new("/etc/pki/ca-trust/source/anchors/cleannet-ca.crt").is_file()
    }
}

/// Whether CleanNet's certificate was imported into a Firefox profile.
#[cfg(target_os = "linux")]
pub fn firefox_has_ca() -> bool {
    let Some(home) = std::env::var_os("HOME").map(PathBuf::from) else { return false };
    [
        ".mozilla/firefox",
        ".config/mozilla/firefox",
        "snap/firefox/common/.mozilla/firefox",
        ".var/app/org.mozilla.firefox/.mozilla/firefox",
    ]
    .iter()
    .filter_map(|dir| std::fs::read_dir(home.join(dir)).ok())
    .flatten()
    .flatten()
    .map(|profile| profile.path())
    .filter(|profile| profile.join("cert9.db").is_file())
    .any(|profile| {
        std::process::Command::new("certutil")
            .args(["-L", "-n", CA_COMMON_NAME, "-d"])
            .arg(format!("sql:{}", profile.display()))
            .output()
            .is_ok_and(|out| out.status.success())
    })
}

pub fn is_ca_installed() -> bool {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let cell = TRUST_CACHE.get_or_init(|| Mutex::new(None));
    if let Ok(guard) = cell.lock() {
        if let Some((at, installed)) = *guard {
            if now.saturating_sub(at) < 4 {
                return installed;
            }
        }
    }
    let installed = if ca_pem_path().is_file() && ca_key_path().is_file() {
        ca_bundle()
            .map(|b| check_ca_installed(&b))
            .unwrap_or(false)
    } else {
        false
    };
    if let Ok(mut guard) = cell.lock() {
        *guard = Some((now, installed));
    }
    installed
}

fn platform_install_note() -> &'static str {
    #[cfg(windows)]
    {
        "Installed in the current Windows user's Trusted Root store. Chrome and Edge trust it automatically; Firefox requires security.enterprise_roots.enabled or importing cleannet-ca.crt manually."
    }
    #[cfg(target_os = "macos")]
    {
        "Installed in your macOS login keychain. Safari, Chrome and Edge trust it once approved; Firefox may require importing cleannet-ca.crt manually."
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        "Added to your NSS browser store (~/.pki/nssdb) or system CA anchors when available. Only browsers are filtered inside HTTPS; terminal tools such as curl and git get domain-level blocking. Firefox gets domain-level blocking too, unless you import cleannet-ca.crt in Settings -> Privacy & Security -> Certificates and restart protection."
    }
}

pub fn ca_info() -> CaInfo {
    let pem = ca_pem_path();
    let cer = ca_cer_path();
    let exists = pem.is_file() && ca_key_path().is_file();
    if !exists {
        return CaInfo {
            exists: false,
            installed: false,
            subject: CA_COMMON_NAME.to_string(),
            fingerprint: String::new(),
            pem_path: pem.display().to_string(),
            cer_path: cer.display().to_string(),
            install_note: platform_install_note().to_string(),
        };
    }
    match ca_bundle() {
        Ok(bundle) => CaInfo {
            exists: true,
            installed: is_ca_installed(),
            subject: CA_COMMON_NAME.to_string(),
            fingerprint: bundle.sha256_colon.clone(),
            pem_path: pem.display().to_string(),
            cer_path: cer.display().to_string(),
            install_note: platform_install_note().to_string(),
        },
        Err(_) => CaInfo {
            exists: false,
            installed: false,
            subject: CA_COMMON_NAME.to_string(),
            fingerprint: String::new(),
            pem_path: pem.display().to_string(),
            cer_path: cer.display().to_string(),
            install_note: platform_install_note().to_string(),
        },
    }
}

pub fn install_ca() -> Result<CaInfo, String> {
    let bundle = ca_bundle()?;
    #[cfg(windows)]
    {
        let cer = ca_cer_path();
        let cer_str = cer.display().to_string();
        let out = run_certutil(&["-user", "-addstore", "Root", &cer_str])?;
        if !out.status.success() && !check_ca_installed(&bundle) {
            let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
            let msg = if err.is_empty() {
                String::from_utf8_lossy(&out.stdout).trim().to_string()
            } else {
                err
            };
            return Err(if msg.is_empty() {
                "Certificate installation was cancelled or denied.".to_string()
            } else {
                msg
            });
        }
    }
    #[cfg(target_os = "macos")]
    {
        let _ = &bundle;
        let home = std::env::var_os("HOME").ok_or("HOME is not set")?;
        let keychain = PathBuf::from(home)
            .join("Library")
            .join("Keychains")
            .join("login.keychain-db");
        let out = std::process::Command::new("security")
            .args(["add-trusted-cert", "-r", "trustRoot", "-k"])
            .arg(&keychain)
            .arg(ca_pem_path())
            .output()
            .map_err(|e| format!("could not run macOS security tool: {e}"))?;
        if !out.status.success() {
            return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());
        }
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let _ = &bundle;
        let pem = ca_pem_path();
        let mut installed_any = false;
        if let Some(home) = std::env::var_os("HOME") {
            let nssdb = PathBuf::from(home).join(".pki").join("nssdb");
            if nssdb.is_dir() {
                if let Ok(out) = std::process::Command::new("certutil")
                    .arg("-d")
                    .arg(format!("sql:{}", nssdb.display()))
                    .args(["-A", "-t", "C,,", "-n", CA_COMMON_NAME, "-i"])
                    .arg(&pem)
                    .output()
                {
                    if out.status.success() {
                        installed_any = true;
                    }
                }
            }
        }
        if !installed_any {
            let pem_quoted = pem.display().to_string().replace('\'', "'\\''");
            let script = if Path::new("/usr/local/share/ca-certificates").is_dir() {
                format!(
                    "cp '{pem_quoted}' /usr/local/share/ca-certificates/cleannet-ca.crt && update-ca-certificates"
                )
            } else {
                format!(
                    "cp '{pem_quoted}' /etc/pki/ca-trust/source/anchors/cleannet-ca.crt && update-ca-trust"
                )
            };
            let out = std::process::Command::new("pkexec")
                .args(["sh", "-c", &script])
                .output()
                .map_err(|e| {
                    format!(
                        "Automatic CA install requires certutil (libnss3-tools) or pkexec ({e}). Import {} manually.",
                        pem.display()
                    )
                })?;
            if !out.status.success() {
                return Err(format!(
                    "Could not install system CA ({}). Import {} manually in your browser.",
                    String::from_utf8_lossy(&out.stderr).trim(),
                    pem.display()
                ));
            }
        }
    }
    invalidate_trust_cache();
    Ok(ca_info())
}

pub fn remove_ca() -> Result<CaInfo, String> {
    let bundle = ca_bundle()?;
    remove_from_stores(&bundle.sha1_hex, || check_ca_installed(&bundle))?;
    invalidate_trust_cache();
    Ok(ca_info())
}

/// Takes CleanNet's root certificate out of the trust stores, then deletes the
/// certificate files and the private key. It never creates a CA. The Windows
/// uninstaller runs it (`cleannet --uninstall`); copies that have no
/// uninstaller run it with `cleannet --remove-certificate`.
pub fn remove_ca_and_key() -> Result<(), String> {
    let result = if ca_pem_path().is_file() && ca_key_path().is_file() {
        remove_ca().map(|_| ())
    } else {
        // The files are gone but the certificate may still be trusted:
        // remove it by name.
        remove_from_stores(CA_COMMON_NAME, ca_name_in_store)
    };
    // The key goes even if the store refused: without it the certificate
    // left behind can't sign anything.
    let dir = certs_dir();
    if dir.exists() {
        if let Err(e) = std::fs::remove_dir_all(&dir) {
            return Err(format!("could not delete {}: {e}", dir.display()));
        }
    }
    if let Ok(mut guard) = CA_STATE.get_or_init(|| Mutex::new(None)).lock() {
        *guard = None;
    }
    invalidate_trust_cache();
    result
}

/// Whether a certificate named like CleanNet's is still trusted, for when its
/// files are gone.
fn ca_name_in_store() -> bool {
    #[cfg(windows)]
    {
        run_certutil(&["-user", "-verifystore", "Root", CA_COMMON_NAME])
            .map(|o| o.status.success())
            .unwrap_or(false)
    }
    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("security")
            .args(["find-certificate", "-c", CA_COMMON_NAME])
            .output()
            .map(|o| o.status.success())
            .unwrap_or(false)
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        false
    }
}

/// `windows_id` is the certificate's SHA-1 thumbprint or its common name;
/// certutil takes either. The other platforms remove it by name.
fn remove_from_stores(windows_id: &str, still_installed: impl Fn() -> bool) -> Result<(), String> {
    #[cfg(windows)]
    {
        let out = run_certutil(&["-user", "-delstore", "Root", windows_id])?;
        if !out.status.success() && still_installed() {
            return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());
        }
    }
    #[cfg(not(windows))]
    let _ = windows_id;
    #[cfg(target_os = "macos")]
    {
        let out = std::process::Command::new("security")
            .args(["delete-certificate", "-c", CA_COMMON_NAME])
            .output()
            .map_err(|e| format!("could not run macOS security tool: {e}"))?;
        if !out.status.success() && still_installed() {
            return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());
        }
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let _ = &still_installed;
        if let Some(home) = std::env::var_os("HOME") {
            let nssdb = PathBuf::from(home).join(".pki").join("nssdb");
            if nssdb.is_dir() {
                let _ = std::process::Command::new("certutil")
                    .arg("-d")
                    .arg(format!("sql:{}", nssdb.display()))
                    .args(["-D", "-n", CA_COMMON_NAME])
                    .output();
            }
        }
        if Path::new("/usr/local/share/ca-certificates/cleannet-ca.crt").is_file() {
            let _ = std::process::Command::new("pkexec")
                .args([
                    "sh",
                    "-c",
                    "rm -f /usr/local/share/ca-certificates/cleannet-ca.crt && update-ca-certificates",
                ])
                .output();
        } else if Path::new("/etc/pki/ca-trust/source/anchors/cleannet-ca.crt").is_file() {
            let _ = std::process::Command::new("pkexec")
                .args([
                    "sh",
                    "-c",
                    "rm -f /etc/pki/ca-trust/source/anchors/cleannet-ca.crt && update-ca-trust",
                ])
                .output();
        }
    }
    Ok(())
}

pub fn regenerate_ca() -> Result<CaInfo, String> {
    if is_ca_installed() {
        let _ = remove_ca();
    }
    let bundle = load_or_create_ca_inner(true)?;
    if let Ok(mut guard) = CA_STATE.get_or_init(|| Mutex::new(None)).lock() {
        *guard = Some(bundle);
    }
    if let Ok(mut cache) = LEAF_CACHE.get_or_init(|| Mutex::new(LeafCache::new())).lock() {
        cache.clear();
    }
    invalidate_trust_cache();
    Ok(ca_info())
}

#[cfg(test)]
mod tests {
    use super::*;
    use rustls::{ClientConfig, ClientConnection, RootCertStore, ServerConfig, ServerConnection};
    use rustls_pki_types::ServerName;
    use std::io::{Read, Write};

    // Windows only: macOS and Linux remove the certificate by name, which would
    // take a real CleanNet CA out of the developer's own trust store.
    #[cfg(windows)]
    #[test]
    fn remove_ca_and_key_deletes_the_certificate_files_and_key() {
        let tmp = std::env::temp_dir().join(format!("cleannet-remove-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        std::env::set_var("CLEARNET_DATA_DIR", &tmp);
        if let Ok(mut guard) = CA_STATE.get_or_init(|| Mutex::new(None)).lock() {
            *guard = None;
        }
        // A CA that was never trusted, so removing it by thumbprint finds
        // nothing in the store and the system asks nothing. Don't test the
        // by-name path here: it would remove a real CleanNet CA.
        let key = KeyPair::generate().expect("key");
        let cert = ca_params().self_signed(&key).expect("self sign");
        std::fs::create_dir_all(certs_dir()).expect("certs dir");
        write_ca_files(&cert.pem(), cert.der().as_ref(), &key.serialize_pem()).expect("write");
        assert!(ca_key_path().is_file());

        remove_ca_and_key().expect("removed");
        assert!(!certs_dir().exists(), "certificate files and key are deleted");
        assert!(CA_STATE.get().and_then(|m| m.lock().ok().map(|g| g.is_none())).unwrap_or(true));

        std::env::remove_var("CLEARNET_DATA_DIR");
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn leaf_certificate_validates_against_ca_in_rustls() {
        install_tls_provider();
        let tmp = std::env::temp_dir().join(format!("cleannet-cert-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(&tmp).expect("temp dir");

        let ca_key = KeyPair::generate().expect("ca key");
        let ca_cert = ca_params().self_signed(&ca_key).expect("self sign");
        let ca_der = CertificateDer::from(ca_cert.der().to_vec());

        let leaf_key = KeyPair::generate().expect("leaf key");
        let mut leaf_params = CertificateParams::new(vec!["ads.example.com".to_string()]).unwrap();
        leaf_params.distinguished_name.push(DnType::CommonName, "ads.example.com");
        leaf_params.use_authority_key_identifier_extension = true;
        leaf_params.key_usages.push(KeyUsagePurpose::DigitalSignature);
        leaf_params.extended_key_usages.push(ExtendedKeyUsagePurpose::ServerAuth);
        let now = OffsetDateTime::now_utc();
        leaf_params.not_before = now - Duration::days(1);
        leaf_params.not_after = now + Duration::days(30);
        let leaf_cert = leaf_params.signed_by(&leaf_key, &ca_cert, &ca_key).expect("sign leaf");

        let mut roots = RootCertStore::empty();
        roots.add(ca_der.clone()).expect("add ca root");
        let client_cfg = Arc::new(
            ClientConfig::builder()
                .with_root_certificates(roots)
                .with_no_client_auth(),
        );
        let server_cfg = Arc::new(
            ServerConfig::builder()
                .with_no_client_auth()
                .with_single_cert(
                    vec![CertificateDer::from(leaf_cert.der().to_vec()), ca_der],
                    PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(leaf_key.serialize_der())),
                )
                .expect("server config"),
        );

        let mut client =
            ClientConnection::new(client_cfg, ServerName::try_from("ads.example.com").unwrap())
                .expect("client conn");
        let mut server = ServerConnection::new(server_cfg).expect("server conn");

        // Drive TLS handshake in memory.
        for _ in 0..16 {
            let mut buf = Vec::new();
            let _ = client.write_tls(&mut buf);
            if !buf.is_empty() {
                server.read_tls(&mut buf.as_slice()).unwrap();
                server.process_new_packets().unwrap();
            }
            let mut sbuf = Vec::new();
            let _ = server.write_tls(&mut sbuf);
            if !sbuf.is_empty() {
                client.read_tls(&mut sbuf.as_slice()).unwrap();
                client.process_new_packets().unwrap();
            }
            if !client.is_handshaking() && !server.is_handshaking() {
                break;
            }
        }
        assert!(!client.is_handshaking());
        assert!(!server.is_handshaking());

        client.writer().write_all(b"ping").unwrap();
        let mut cbuf = Vec::new();
        client.write_tls(&mut cbuf).unwrap();
        server.read_tls(&mut cbuf.as_slice()).unwrap();
        server.process_new_packets().unwrap();
        let mut got = [0u8; 4];
        server.reader().read_exact(&mut got).unwrap();
        assert_eq!(&got, b"ping");

        let _ = std::fs::remove_dir_all(&tmp);
    }
}

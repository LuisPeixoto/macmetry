//! Who signed an executable, as macOS itself judges it.
//!
//! The signature is checked against Apple's certificate chain before a developer's name is shown, so a program that
//! only *claims* a name is reported as unverified. The resources inside an app bundle are not hashed (that reads the
//! whole bundle), so this says who signed the program, not that nothing next to it was changed.

use crate::cf::{CFTypeRef, Owned, string_from};
use std::ffi::c_void;
use std::path::Path;

/// What a signature says about a program.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(tag = "kind", content = "name", rename_all = "snake_case")]
pub enum Signer {
    /// Part of macOS or signed by Apple.
    Apple,
    /// A developer or the Mac App Store, verified against Apple's chain.
    Developer(String),
    /// Signed locally without a certificate, so it says nothing about who made it.
    AdHoc,
    /// Signed, but not by a certificate macOS can trace to Apple.
    Unverified,
    Unsigned,
}

/// `kSecCSSigningInformation`: include the certificates.
const SIGNING_INFORMATION: u32 = 1 << 1;
/// `kSecCSDoNotValidateResources`.
const SKIP_RESOURCES: u32 = 1 << 2;
/// `kSecCodeSignatureAdhoc`.
const ADHOC: i64 = 1 << 1;

#[link(name = "Security", kind = "framework")]
unsafe extern "C" {
    static kSecCodeInfoCertificates: CFTypeRef;
    static kSecCodeInfoFlags: CFTypeRef;
    static kSecCodeInfoIdentifier: CFTypeRef;
    static kSecCodeInfoTeamIdentifier: CFTypeRef;
    fn SecStaticCodeCreateWithPath(path: CFTypeRef, flags: u32, out: *mut CFTypeRef) -> i32;
    fn SecCodeCopySigningInformation(code: CFTypeRef, flags: u32, out: *mut CFTypeRef) -> i32;
    fn SecRequirementCreateWithString(text: CFTypeRef, flags: u32, out: *mut CFTypeRef) -> i32;
    fn SecStaticCodeCheckValidity(code: CFTypeRef, flags: u32, requirement: CFTypeRef) -> i32;
    fn SecCertificateCopySubjectSummary(certificate: CFTypeRef) -> CFTypeRef;
}

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    fn CFURLCreateFromFileSystemRepresentation(
        alloc: CFTypeRef,
        bytes: *const u8,
        len: isize,
        is_directory: u8,
    ) -> CFTypeRef;
}

/// The developer's name in a certificate's subject, without the type of certificate or the team in brackets.
pub fn developer_name(subject: &str, team: Option<&str>) -> String {
    for prefix in ["Developer ID Application: ", "Apple Development: ", "Apple Distribution: "] {
        if let Some(rest) = subject.strip_prefix(prefix) {
            return rest.rsplit_once(" (").map_or(rest, |(name, _)| name).to_string();
        }
    }
    // The Mac App Store signs every app with the same certificate; only the team tells them apart.
    match team {
        Some(team) => format!("App Store · {team}"),
        None => "App Store".to_string(),
    }
}

fn requirement(text: &str) -> Option<Owned> {
    let text = Owned::string(text)?;
    let mut out: CFTypeRef = std::ptr::null();
    // SAFETY: `text` is a valid CFString and `out` a valid out pointer.
    let rc = unsafe { SecRequirementCreateWithString(text.as_ptr(), 0, &mut out) };
    // SAFETY: on success `out` is a new object the caller owns.
    (rc == 0).then(|| unsafe { Owned::from_create(out) })?
}

fn satisfies(code: &Owned, text: &str) -> bool {
    requirement(text).is_some_and(|needed| {
        // SAFETY: both objects are valid for the call.
        unsafe { SecStaticCodeCheckValidity(code.as_ptr(), SKIP_RESOURCES, needed.as_ptr()) == 0 }
    })
}

/// Reads and checks the signature of the program at `path`. `None` when it cannot be opened.
pub fn signer_of(path: &Path) -> Option<Signer> {
    use std::os::unix::ffi::OsStrExt;
    let bytes = path.as_os_str().as_bytes();
    // SAFETY: `bytes` is valid for `len` bytes.
    let url = unsafe {
        Owned::from_create(CFURLCreateFromFileSystemRepresentation(
            std::ptr::null(),
            bytes.as_ptr(),
            bytes.len() as isize,
            0,
        ))
    }?;
    let mut code: CFTypeRef = std::ptr::null();
    // SAFETY: `url` is a valid CFURL and `code` a valid out pointer.
    if unsafe { SecStaticCodeCreateWithPath(url.as_ptr(), 0, &mut code) } != 0 {
        return None;
    }
    // SAFETY: on success `code` is a new object the caller owns.
    let code = unsafe { Owned::from_create(code) }?;
    let mut info: CFTypeRef = std::ptr::null();
    // SAFETY: `code` is valid and `info` a valid out pointer.
    if unsafe { SecCodeCopySigningInformation(code.as_ptr(), SIGNING_INFORMATION, &mut info) } != 0 {
        return None;
    }
    // SAFETY: on success `info` is a new dictionary the caller owns.
    let info = unsafe { Owned::from_create(info) }?;
    // SAFETY: the keys are constant CFStrings provided by the framework.
    let (certificates, flags, identifier, team) = unsafe {
        (
            info.entry(kSecCodeInfoCertificates),
            info.entry(kSecCodeInfoFlags),
            info.entry(kSecCodeInfoIdentifier),
            info.entry(kSecCodeInfoTeamIdentifier),
        )
    };
    if identifier.is_none() {
        return Some(Signer::Unsigned);
    }
    // SAFETY: a borrowed CFNumber from `info`, retained so `Owned` can manage it.
    let flags = flags.and_then(|f| unsafe { Owned::retain(f) }).and_then(|f| f.to_value().as_i64());
    if flags.is_some_and(|f| f & ADHOC != 0) {
        return Some(Signer::AdHoc);
    }
    if satisfies(&code, "anchor apple") {
        return Some(Signer::Apple);
    }
    if !satisfies(&code, "anchor apple generic") {
        return Some(Signer::Unverified);
    }
    // SAFETY: a borrowed CFString from `info`, checked by `string_from`.
    let team = team.and_then(|t| unsafe { string_from(t) });
    // SAFETY: a borrowed array from `info`, retained so `Owned` can manage it.
    let subject = certificates.and_then(|c| unsafe { Owned::retain(c) }).and_then(|chain| {
        let leaf: *const c_void = *chain.array_items().first()?;
        // SAFETY: the first item of the chain is the leaf certificate; the summary is a new string or null.
        let summary = unsafe { Owned::from_create(SecCertificateCopySubjectSummary(leaf)) }?;
        summary.to_value().as_str().map(str::to_string)
    });
    Some(match subject {
        Some(subject) => Signer::Developer(developer_name(&subject, team.as_deref())),
        None => Signer::Unverified,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trims_the_certificate_kind_and_the_team() {
        assert_eq!(developer_name("Developer ID Application: Docker Inc (9BNSXJN65R)", None), "Docker Inc");
        assert_eq!(developer_name("Developer ID Application: No Team", None), "No Team");
        assert_eq!(developer_name("Apple Mac OS Application Signing", Some("ABC123")), "App Store · ABC123");
        assert_eq!(developer_name("Apple Mac OS Application Signing", None), "App Store");
    }

    #[test]
    fn a_system_program_is_apples() {
        assert_eq!(signer_of(Path::new("/bin/ls")), Some(Signer::Apple));
    }

    #[test]
    fn a_script_is_unsigned_and_a_missing_file_says_nothing() {
        let dir = std::env::temp_dir().join(format!("macmetry-signature-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let script = dir.join("script.sh");
        std::fs::write(&script, "#!/bin/sh\n").unwrap();
        assert_eq!(signer_of(&script), Some(Signer::Unsigned));
        assert_eq!(signer_of(&dir.join("missing")), None);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_program_built_here_is_signed_ad_hoc_or_not_at_all() {
        let me = std::env::current_exe().unwrap();
        // Apple silicon's linker signs ad hoc; on Intel a build may be unsigned.
        assert!(matches!(signer_of(&me), Some(Signer::AdHoc | Signer::Unsigned)), "{:?}", signer_of(&me));
    }
}

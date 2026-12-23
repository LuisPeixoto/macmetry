//! Reads one folder with `getattrlistbulk`, which returns names and sizes of many entries per system call.

use std::ffi::CString;
use std::io;
use std::os::unix::ffi::OsStrExt;
use std::path::Path;

const ATTR_CMN_NAME: u32 = 0x0000_0001;
const ATTR_CMN_DEVID: u32 = 0x0000_0002;
const ATTR_CMN_OBJTYPE: u32 = 0x0000_0008;
const ATTR_CMN_MODTIME: u32 = 0x0000_0400;
const ATTR_CMN_FILEID: u32 = 0x0200_0000;
const ATTR_CMN_ERROR: u32 = 0x2000_0000;
const ATTR_FILE_LINKCOUNT: u32 = 0x0000_0001;
const ATTR_CMNEXT_EXT_FLAGS: u32 = 0x0000_0200;
/// The file may share blocks with another: it was cloned.
const EF_MAY_SHARE_BLOCKS: u64 = 0x0000_0001;
/// The contents are only in the cloud.
const SF_DATALESS: u32 = 0x4000_0000;
const VREG: u32 = 1;
const VDIR: u32 = 2;
const VLNK: u32 = 5;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    File,
    Folder,
    Link,
    Other,
}

/// One entry of a folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Meta {
    pub name: String,
    pub kind: Kind,
    pub dev: u32,
    pub inode: u64,
    /// Seconds since the Unix epoch.
    pub modified: i64,
    /// Bytes allocated on the volume. Zero for folders.
    pub allocated: u64,
    /// Number of names this file has.
    pub links: u32,
    pub cloned: bool,
    /// Kept only in iCloud: reading it would download it.
    pub dataless: bool,
    /// Another file system is mounted here.
    pub mount_point: bool,
    /// The attributes could not be read.
    pub error: bool,
}

/// An open folder, closed when dropped.
struct Fd(libc::c_int);

impl Drop for Fd {
    fn drop(&mut self) {
        // SAFETY: the descriptor was opened by us and is closed once.
        unsafe { libc::close(self.0) };
    }
}

/// A cursor over the attribute buffer that never reads past its end.
struct Cursor<'a> {
    data: &'a [u8],
    at: usize,
}

impl<'a> Cursor<'a> {
    fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        let slice = self.data.get(self.at..self.at.checked_add(n)?)?;
        self.at += n;
        Some(slice)
    }
    fn u32(&mut self) -> Option<u32> {
        Some(u32::from_ne_bytes(self.take(4)?.try_into().ok()?))
    }
    fn u64(&mut self) -> Option<u64> {
        Some(u64::from_ne_bytes(self.take(8)?.try_into().ok()?))
    }
}

/// Parses one record. The attributes come in the order of their bits, common first, then folder or file, then the
/// extended common ones, and only those the returned set names are present.
fn parse(record: &[u8]) -> Option<Meta> {
    let mut c = Cursor { data: record, at: 4 };
    let (common, _vol, dir, file, fork) = (c.u32()?, c.u32()?, c.u32()?, c.u32()?, c.u32()?);
    let mut meta = Meta {
        name: String::new(),
        kind: Kind::Other,
        dev: 0,
        inode: 0,
        modified: 0,
        allocated: 0,
        links: 1,
        cloned: false,
        dataless: false,
        mount_point: false,
        error: false,
    };
    if common & ATTR_CMN_ERROR != 0 {
        meta.error = c.u32()? != 0;
    }
    if common & ATTR_CMN_NAME != 0 {
        let at = c.at;
        let offset = c.u32()? as i32;
        let length = c.u32()? as usize;
        let start = at.checked_add_signed(offset as isize)?;
        let bytes = record.get(start..start.checked_add(length)?)?;
        let bytes = bytes.split(|&b| b == 0).next().unwrap_or_default();
        meta.name = String::from_utf8_lossy(bytes).into_owned();
    }
    if common & ATTR_CMN_DEVID != 0 {
        meta.dev = c.u32()?;
    }
    if common & ATTR_CMN_OBJTYPE != 0 {
        meta.kind = match c.u32()? {
            VREG => Kind::File,
            VDIR => Kind::Folder,
            VLNK => Kind::Link,
            _ => Kind::Other,
        };
    }
    if common & ATTR_CMN_MODTIME != 0 {
        meta.modified = c.u64()? as i64;
        c.u64()?;
    }
    if common & libc::ATTR_CMN_FLAGS != 0 {
        meta.dataless = c.u32()? & SF_DATALESS != 0;
    }
    if common & ATTR_CMN_FILEID != 0 {
        meta.inode = c.u64()?;
    }
    if dir & libc::ATTR_DIR_MOUNTSTATUS != 0 {
        meta.mount_point = c.u32()? & libc::DIR_MNTSTATUS_MNTPOINT != 0;
    }
    if file & ATTR_FILE_LINKCOUNT != 0 {
        meta.links = c.u32()?;
    }
    if file & libc::ATTR_FILE_ALLOCSIZE != 0 {
        meta.allocated = c.u64()?;
    }
    if fork & ATTR_CMNEXT_EXT_FLAGS != 0 {
        meta.cloned = c.u64()? & EF_MAY_SHARE_BLOCKS != 0;
    }
    Some(meta)
}

/// Every entry of `path`, which must be a folder and not a link to one.
pub fn read_folder(path: &Path) -> io::Result<Vec<Meta>> {
    let c_path = CString::new(path.as_os_str().as_bytes()).map_err(|_| io::Error::from(io::ErrorKind::InvalidInput))?;
    // SAFETY: `c_path` is a NUL-terminated string.
    let fd = unsafe { libc::open(c_path.as_ptr(), libc::O_RDONLY | libc::O_DIRECTORY | libc::O_NOFOLLOW) };
    if fd < 0 {
        return Err(io::Error::last_os_error());
    }
    let fd = Fd(fd);
    // SAFETY: a zeroed `attrlist` is valid: plain integers.
    let mut wanted: libc::attrlist = unsafe { std::mem::zeroed() };
    wanted.bitmapcount = libc::ATTR_BIT_MAP_COUNT;
    wanted.commonattr = libc::ATTR_CMN_RETURNED_ATTRS
        | ATTR_CMN_ERROR
        | ATTR_CMN_NAME
        | ATTR_CMN_DEVID
        | ATTR_CMN_OBJTYPE
        | ATTR_CMN_MODTIME
        | libc::ATTR_CMN_FLAGS
        | ATTR_CMN_FILEID;
    wanted.dirattr = libc::ATTR_DIR_MOUNTSTATUS;
    wanted.fileattr = ATTR_FILE_LINKCOUNT | libc::ATTR_FILE_ALLOCSIZE;
    wanted.forkattr = ATTR_CMNEXT_EXT_FLAGS;

    // `u64` storage keeps the buffer aligned for the kernel.
    let mut buf = vec![0u64; 16 * 1024];
    let size = buf.len() * 8;
    let mut out = Vec::new();
    loop {
        // SAFETY: `wanted` is a valid attribute list and `buf` has `size` writable bytes.
        let count = unsafe {
            libc::getattrlistbulk(
                fd.0,
                (&mut wanted as *mut libc::attrlist).cast(),
                buf.as_mut_ptr().cast(),
                size,
                u64::from(libc::FSOPT_ATTR_CMN_EXTENDED),
            )
        };
        if count < 0 {
            return Err(io::Error::last_os_error());
        }
        if count == 0 {
            return Ok(out);
        }
        // SAFETY: `buf` is `size` initialized bytes.
        let bytes: &[u8] = unsafe { std::slice::from_raw_parts(buf.as_ptr().cast(), size) };
        let mut at = 0usize;
        for _ in 0..count {
            let Some(head) = bytes.get(at..at + 4) else { break };
            let length = u32::from_ne_bytes([head[0], head[1], head[2], head[3]]) as usize;
            let Some(record) = bytes.get(at..at + length).filter(|_| length >= 24) else { break };
            if let Some(meta) = parse(record) {
                out.push(meta);
            }
            at += length;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_cut_record_is_refused_and_never_panics() {
        let mut record = vec![0u8; 64];
        record[4..8].copy_from_slice(&(ATTR_CMN_NAME | ATTR_CMN_FILEID).to_ne_bytes());
        record[24..28].copy_from_slice(&1000u32.to_ne_bytes()); // a name that points outside
        assert!(parse(&record).is_none());
        for end in 0..record.len() {
            let _ = parse(&record[..end]);
        }
    }

    #[test]
    fn reads_names_sizes_and_kinds() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("a b é.bin"), vec![1u8; 100_000]).unwrap();
        std::fs::create_dir(dir.path().join("sub")).unwrap();
        std::os::unix::fs::symlink("/", dir.path().join("link")).unwrap();
        let mut found = read_folder(dir.path()).unwrap();
        found.sort_by(|a, b| a.name.cmp(&b.name));
        let names: Vec<_> = found.iter().map(|m| (m.name.as_str(), m.kind)).collect();
        assert_eq!(names, [("a b é.bin", Kind::File), ("link", Kind::Link), ("sub", Kind::Folder)]);
        let file = &found[0];
        assert!(file.allocated >= 100_000 && file.allocated < 200_000, "{}", file.allocated);
        assert!(file.inode > 0 && file.modified > 1_600_000_000 && file.links == 1 && !file.dataless);
        assert!(!found[2].mount_point);
    }

    #[test]
    fn a_link_to_a_folder_is_not_followed() {
        let dir = tempfile::tempdir().unwrap();
        std::os::unix::fs::symlink("/", dir.path().join("link")).unwrap();
        assert!(read_folder(&dir.path().join("link")).is_err());
    }
}

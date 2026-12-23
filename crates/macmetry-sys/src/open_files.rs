//! The files a process holds open, its working folder and its arguments. The kernel answers only for this user's
//! processes.

/// The most open files read from one process.
const MAX_DESCRIPTORS: usize = 4096;
const PROC_PIDFDVNODEPATHINFO: libc::c_int = 2;

/// `struct vnode_fdinfowithpath`: the file's open flags and offsets, which are not used here, then its path.
#[repr(C)]
struct VnodeFdInfo {
    file: [u64; 3],
    path: libc::vnode_info_path,
}

fn path_text(path: &libc::vnode_info_path) -> Option<String> {
    let bytes: Vec<u8> = path.vip_path.iter().flatten().map(|&c| c as u8).take_while(|&c| c != 0).collect();
    (!bytes.is_empty()).then(|| String::from_utf8_lossy(&bytes).into_owned())
}

/// The paths of the files and folders `pid` has open.
pub fn open_files(pid: i32) -> Vec<String> {
    let size = std::mem::size_of::<libc::proc_fdinfo>();
    // SAFETY: a null buffer asks only for the number of bytes needed.
    let needed = unsafe { libc::proc_pidinfo(pid, libc::PROC_PIDLISTFDS, 0, std::ptr::null_mut(), 0) };
    let count = usize::try_from(needed).unwrap_or(0) / size;
    if count == 0 {
        return Vec::new();
    }
    // SAFETY: a zeroed `proc_fdinfo` is two plain integers.
    let mut fds: Vec<libc::proc_fdinfo> = vec![unsafe { std::mem::zeroed() }; count.min(MAX_DESCRIPTORS)];
    let bytes = (fds.len() * size) as libc::c_int;
    // SAFETY: `fds` has `bytes` writable bytes.
    let filled = unsafe { libc::proc_pidinfo(pid, libc::PROC_PIDLISTFDS, 0, fds.as_mut_ptr().cast(), bytes) };
    fds.truncate(usize::try_from(filled).unwrap_or(0) / size);
    let info_size = std::mem::size_of::<VnodeFdInfo>() as libc::c_int;
    fds.iter()
        .filter(|fd| fd.proc_fdtype == libc::PROX_FDTYPE_VNODE as u32)
        .filter_map(|fd| {
            // SAFETY: a zeroed structure of integers and character arrays is valid.
            let mut info: VnodeFdInfo = unsafe { std::mem::zeroed() };
            // SAFETY: `info` has `info_size` writable bytes.
            let got = unsafe {
                libc::proc_pidfdinfo(
                    pid,
                    fd.proc_fd,
                    PROC_PIDFDVNODEPATHINFO,
                    (&mut info as *mut VnodeFdInfo).cast(),
                    info_size,
                )
            };
            if got == info_size { path_text(&info.path) } else { None }
        })
        .collect()
}

/// The working folder of `pid`.
pub fn working_folder(pid: i32) -> Option<String> {
    // SAFETY: a zeroed structure of integers and character arrays is valid.
    let mut info: libc::proc_vnodepathinfo = unsafe { std::mem::zeroed() };
    let size = std::mem::size_of::<libc::proc_vnodepathinfo>() as libc::c_int;
    // SAFETY: `info` has `size` writable bytes.
    let got = unsafe {
        libc::proc_pidinfo(
            pid,
            libc::PROC_PIDVNODEPATHINFO,
            0,
            (&mut info as *mut libc::proc_vnodepathinfo).cast(),
            size,
        )
    };
    if got == size { path_text(&info.pvi_cdir) } else { None }
}

/// The full path of the program `pid` runs.
pub fn executable_path(pid: i32) -> Option<String> {
    let mut buf = [0u8; libc::PROC_PIDPATHINFO_MAXSIZE as usize];
    // SAFETY: `buf` has the size passed.
    let len = unsafe { libc::proc_pidpath(pid, buf.as_mut_ptr().cast(), buf.len() as u32) };
    (len > 0).then(|| String::from_utf8_lossy(&buf[..len as usize]).into_owned())
}

/// Parses `KERN_PROCARGS2`: the number of arguments, the program path, padding, then the arguments. What follows them
/// is the environment, which is never read.
pub fn parse_arguments(data: &[u8]) -> Vec<String> {
    let Some(head) = data.get(..4) else { return Vec::new() };
    let count = i32::from_ne_bytes([head[0], head[1], head[2], head[3]]).clamp(0, 64) as usize;
    let rest = &data[4..];
    let after_path = rest.iter().position(|&b| b == 0).unwrap_or(rest.len());
    let rest = &rest[after_path..];
    let start = rest.iter().position(|&b| b != 0).unwrap_or(rest.len());
    rest[start..].split(|&b| b == 0).take(count).map(|a| String::from_utf8_lossy(a).into_owned()).collect()
}

/// The arguments `pid` was started with. They can hold secrets: take only what is needed and do not keep them.
pub fn arguments(pid: i32) -> Vec<String> {
    let mut mib = [libc::CTL_KERN, libc::KERN_PROCARGS2, pid];
    let mut size = 0usize;
    // SAFETY: a null buffer asks only for the size.
    let rc = unsafe { libc::sysctl(mib.as_mut_ptr(), 3, std::ptr::null_mut(), &mut size, std::ptr::null_mut(), 0) };
    if rc != 0 || size == 0 || size > 2 << 20 {
        return Vec::new();
    }
    let mut buf = vec![0u8; size];
    // SAFETY: `buf` has `size` writable bytes.
    let rc = unsafe { libc::sysctl(mib.as_mut_ptr(), 3, buf.as_mut_ptr().cast(), &mut size, std::ptr::null_mut(), 0) };
    if rc != 0 {
        return Vec::new();
    }
    buf.truncate(size);
    parse_arguments(&buf)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_this_process() {
        let me = std::process::id() as i32;
        let file = std::env::temp_dir().join(format!("mm-open-{me}.txt"));
        let held = std::fs::File::create(&file).unwrap();
        let found = open_files(me);
        assert!(found.iter().any(|p| p.ends_with(&format!("mm-open-{me}.txt"))), "{found:?}");
        drop(held);
        std::fs::remove_file(file).unwrap();
        assert!(working_folder(me).is_some_and(|w| w.starts_with('/')));
        assert!(executable_path(me).is_some_and(|p| p.contains("macmetry_sys")));
        assert!(arguments(me).first().is_some_and(|a| a.contains("macmetry_sys")));
        assert!(open_files(-1).is_empty() && arguments(-1).is_empty());
    }

    #[test]
    fn arguments_stop_at_their_count_so_the_environment_is_never_read() {
        let mut data = 2i32.to_ne_bytes().to_vec();
        data.extend_from_slice(b"/bin/node\0\0\0node\0app.js\0TOKEN=secret\0");
        assert_eq!(parse_arguments(&data), ["node", "app.js"]);
        assert!(parse_arguments(&[]).is_empty());
        assert!(parse_arguments(&(-5i32).to_ne_bytes()).is_empty());
    }
}

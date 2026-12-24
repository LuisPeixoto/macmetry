//! IOKit's plug-in interfaces, which are COM objects: what the SMART and USB readers share.

use crate::cf::{CFTypeRef, Owned};
use crate::error::{Result, SysError};
use crate::iokit::Service;
use std::ffi::c_void;

/// `CFUUIDBytes`, passed by value to `QueryInterface`.
#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct Uuid(pub [u8; 16]);

const PLUGIN_INTERFACE: Uuid =
    Uuid([0xC2, 0x44, 0xE8, 0x58, 0x10, 0x9C, 0x11, 0xD4, 0x91, 0xD4, 0x00, 0x50, 0xE4, 0xC6, 0x42, 0x6F]);

/// The start of every COM-style interface.
#[repr(C)]
pub(crate) struct Unknown {
    reserved: *const c_void,
    query_interface: unsafe extern "C" fn(*mut c_void, Uuid, *mut *mut c_void) -> i32,
    add_ref: unsafe extern "C" fn(*mut c_void) -> u32,
    release: unsafe extern "C" fn(*mut c_void) -> u32,
}

#[link(name = "IOKit", kind = "framework")]
unsafe extern "C" {
    fn IOCreatePlugInInterfaceForService(
        service: u32,
        plugin_type: CFTypeRef,
        interface_type: CFTypeRef,
        interface: *mut *mut *mut Unknown,
        score: *mut i32,
    ) -> i32;
    fn IODestroyPlugInInterface(interface: *mut *mut Unknown) -> i32;
}

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    fn CFUUIDCreateFromUUIDBytes(alloc: CFTypeRef, bytes: Uuid) -> CFTypeRef;
}

fn uuid(bytes: Uuid) -> Result<Owned> {
    // SAFETY: a null allocator means the default one; the result follows the Create rule.
    unsafe { Owned::from_create(CFUUIDCreateFromUUIDBytes(std::ptr::null(), bytes)) }
        .ok_or_else(|| SysError::parse("a plug-in identifier", "it could not be created"))
}

/// An interface to a service and the plug-in that made it, both released on drop. `M` is the interface's table of
/// functions, which starts with `Unknown`.
pub(crate) struct Interface<M> {
    plugin: *mut *mut Unknown,
    methods: *mut *mut M,
}

impl<M> Interface<M> {
    pub fn open(service: &Service, client: Uuid, wanted: Uuid) -> Result<Self> {
        let (client, base) = (uuid(client)?, uuid(PLUGIN_INTERFACE)?);
        let mut plugin: *mut *mut Unknown = std::ptr::null_mut();
        let mut score = 0i32;
        // SAFETY: the service is alive, both identifiers are CFUUIDs and the out pointers are valid.
        let rc = unsafe {
            IOCreatePlugInInterfaceForService(service.raw(), client.as_ptr(), base.as_ptr(), &mut plugin, &mut score)
        };
        if rc != 0 || plugin.is_null() {
            return Err(SysError::kern("IOCreatePlugInInterfaceForService", rc));
        }
        let mut found: *mut c_void = std::ptr::null_mut();
        // SAFETY: `plugin` is a live interface whose table starts with `Unknown`.
        let result = unsafe { ((**plugin).query_interface)(plugin.cast(), wanted, &mut found) };
        if result != 0 || found.is_null() {
            // SAFETY: the plug-in was created above and is destroyed once.
            unsafe { IODestroyPlugInInterface(plugin) };
            return Err(SysError::kern("QueryInterface", result));
        }
        Ok(Self { plugin, methods: found.cast() })
    }

    pub fn table(&self) -> &M {
        // SAFETY: `methods` points at the interface's table, alive until drop.
        unsafe { &**self.methods }
    }

    pub fn this(&self) -> *mut c_void {
        self.methods.cast()
    }
}

impl<M> Drop for Interface<M> {
    fn drop(&mut self) {
        // SAFETY: every interface table starts with `Unknown`; each pointer is released exactly once.
        unsafe {
            let unknown = self.methods.cast::<*mut Unknown>();
            ((**unknown).release)(self.this());
            IODestroyPlugInInterface(self.plugin);
        }
    }
}

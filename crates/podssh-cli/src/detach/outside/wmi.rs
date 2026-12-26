//! `Win32_Process.Create` of WMI, by COM alone: PowerShell takes half a
//! second and can be forbidden. The new process is a child of WMI's service,
//! runs as the caller, in its session and with its rights, and is in no job
//! of the caller's. `DETACHED_PROCESS` is the one flag against a window that
//! this method takes; it refuses `CREATE_NO_WINDOW` (return value 21).
//!
//! `windows-sys` has the functions of COM and no interfaces, so the few
//! methods used here are called by their number in the interface's table, as
//! wbemcli.h orders them.

use std::ffi::c_void;
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Mutex, PoisonError, Weak};
use std::time::Duration;

use windows_sys::core::{BSTR, GUID, HRESULT, PCWSTR};
use windows_sys::Win32::Foundation::{SysAllocString, SysFreeString};
use windows_sys::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoSetProxyBlanket, CoUninitialize, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED,
    EOAC_NONE, RPC_C_AUTHN_LEVEL_CALL, RPC_C_IMP_LEVEL_IMPERSONATE,
};
use windows_sys::Win32::System::Threading::DETACHED_PROCESS;

const LOCATOR: GUID = GUID::from_u128(0x4590f811_1d3a_11d0_891f_00aa004b2e24);
const I_LOCATOR: GUID = GUID::from_u128(0xdc12a687_737f_11cf_884d_00aa004b2e24);
/// `RPC_C_AUTHN_WINNT` and `RPC_C_AUTHZ_NONE` of rpcdce.h.
const AUTHN_WINNT: u32 = 10;
const AUTHZ_NONE: u32 = 0;

// The numbers of the methods.
const RELEASE: usize = 2;
const LOCATOR_CONNECT: usize = 3;
const SERVICES_GET_OBJECT: usize = 6;
const SERVICES_EXEC_METHOD: usize = 24;
const OBJECT_GET: usize = 4;
const OBJECT_PUT: usize = 5;
const OBJECT_SPAWN: usize = 15;
const OBJECT_METHOD: usize = 19;

// The kinds of a VARIANT.
const VT_I4: u16 = 3;
const VT_BSTR: u16 = 8;
const VT_UNKNOWN: u16 = 13;

/// A `VARIANT` that holds a number or a pointer.
#[repr(C)]
#[derive(Default)]
struct Variant {
    kind: u16,
    reserved: [u16; 3],
    value: u64,
    #[cfg(target_pointer_width = "64")]
    more: u64,
}

/// A COM object, released when dropped.
struct Object(*mut c_void);

impl Object {
    /// The method `number` of the object's table, as a function of type `F`.
    ///
    /// # Safety
    /// `F` is the type of that method.
    unsafe fn method<F: Copy>(&self, number: usize) -> F {
        const { assert!(size_of::<F>() == size_of::<*const c_void>()) };
        // SAFETY: a live COM object begins with the pointer to its table.
        unsafe {
            let table = *self.0.cast::<*const *const c_void>();
            std::mem::transmute_copy(&*table.add(number))
        }
    }
}

impl Drop for Object {
    fn drop(&mut self) {
        // SAFETY: IUnknown::Release, once for the reference that `self` has.
        unsafe { self.method::<unsafe extern "system" fn(*mut c_void) -> u32>(RELEASE)(self.0) };
    }
}

struct Text(BSTR);

impl Text {
    fn new(text: &str) -> Text {
        // SAFETY: a text with its NUL, copied by the call.
        Text(unsafe { SysAllocString(wide(text).as_ptr()) })
    }
}

impl Drop for Text {
    fn drop(&mut self) {
        // SAFETY: made by SysAllocString, freed once.
        unsafe { SysFreeString(self.0) };
    }
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

fn done(what: &str, result: HRESULT) -> Result<(), String> {
    if result < 0 {
        Err(format!("WMI: {what}: error 0x{result:08x}"))
    } else {
        Ok(())
    }
}

/// The object that `call` puts into its pointer.
fn made(what: &str, call: impl FnOnce(*mut *mut c_void) -> HRESULT) -> Result<Object, String> {
    let mut at = null_mut();
    done(what, call(&mut at))?;
    if at.is_null() {
        Err(format!("WMI: {what}: nothing came"))
    } else {
        Ok(Object(at))
    }
}

/// The call that was given up, while its thread still waits for the service.
/// Calls take turns at it.
pub(super) static LEFT: Mutex<Weak<AtomicBool>> = Mutex::new(Weak::new());

/// Start the program of `line`; its pid. On a thread of its own: COM is set
/// up for a thread, and a service that does not answer has a limit. A call that
/// was given up starts nothing where the service had not got it yet, and while
/// it waits there is no other.
pub(super) fn create(line: String, limit: Duration) -> Result<u32, String> {
    let mut left = LEFT.lock().unwrap_or_else(PoisonError::into_inner);
    if left.strong_count() > 0 {
        return Err("WMI: it has not answered the call before this one yet".into());
    }
    let (tell, told) = mpsc::channel();
    let given_up = Arc::new(AtomicBool::new(false));
    let own = given_up.clone();
    let work = move || {
        // SAFETY: undone below on this thread, once each object is released.
        let ready = unsafe { CoInitializeEx(null(), COINIT_MULTITHREADED as u32) };
        let _ = tell.send(done("COM", ready).and_then(|()| process(&line, &own)));
        if ready >= 0 {
            // SAFETY: the pair of the call above.
            unsafe { CoUninitialize() };
        }
    };
    std::thread::Builder::new()
        .name("detach-wmi".into())
        .spawn(work)
        .map_err(|e| format!("no thread: {}", podssh_ws::text::said(&e)))?;
    told.recv_timeout(limit).unwrap_or_else(|_| {
        given_up.store(true, Ordering::SeqCst);
        *left = Arc::downgrade(&given_up);
        Err(format!("WMI: no answer within {} s", limit.as_secs()))
    })
}

fn process(line: &str, given_up: &AtomicBool) -> Result<u32, String> {
    // SAFETY: the class and the interface of the locator, in this process.
    let locator = made("its locator", |at| unsafe {
        CoCreateInstance(&LOCATOR, null_mut(), CLSCTX_INPROC_SERVER, &I_LOCATOR, at)
    })?;
    type Connect = unsafe extern "system" fn(
        *mut c_void,
        BSTR,
        BSTR,
        BSTR,
        BSTR,
        i32,
        BSTR,
        *mut c_void,
        *mut *mut c_void,
    ) -> HRESULT;
    let space = Text::new(r"ROOT\CIMV2");
    // SAFETY: IWbemLocator::ConnectServer, as this user, on this host.
    let services = made("its service", |at| unsafe {
        let connect: Connect = locator.method(LOCATOR_CONNECT);
        connect(locator.0, space.0, null(), null(), null(), 0, null(), null_mut(), at)
    })?;
    // The service acts as this user.
    // SAFETY: the proxy of the service, with no identity but the process's.
    done("its rights", unsafe {
        CoSetProxyBlanket(
            services.0,
            AUTHN_WINNT,
            AUTHZ_NONE,
            null(),
            RPC_C_AUTHN_LEVEL_CALL,
            RPC_C_IMP_LEVEL_IMPERSONATE,
            null(),
            EOAC_NONE as u32,
        )
    })?;

    let class = class(&services, "Win32_Process")?;
    type Method = unsafe extern "system" fn(*mut c_void, PCWSTR, i32, *mut *mut c_void, *mut *mut c_void) -> HRESULT;
    let name = wide("Create");
    // SAFETY: IWbemClassObject::GetMethod: the class of the method's input.
    let input = made("the method", |at| unsafe {
        class.method::<Method>(OBJECT_METHOD)(class.0, name.as_ptr(), 0, at, null_mut())
    })?;
    let input = spawn(&input)?;
    let how = spawn(&self::class(&services, "Win32_ProcessStartup")?)?;
    put(&how, "CreateFlags", VT_I4, u64::from(DETACHED_PROCESS))?;
    put(&how, "ShowWindow", VT_I4, 0)?;
    let line = Text::new(line);
    put(&input, "CommandLine", VT_BSTR, line.0 as u64)?;
    put(&input, "ProcessStartupInformation", VT_UNKNOWN, how.0 as u64)?;

    type Exec = unsafe extern "system" fn(
        *mut c_void,
        BSTR,
        BSTR,
        i32,
        *mut c_void,
        *mut c_void,
        *mut *mut c_void,
        *mut *mut c_void,
    ) -> HRESULT;
    let (path, name) = (Text::new("Win32_Process"), Text::new("Create"));
    if given_up.load(Ordering::SeqCst) {
        return Err("WMI: the call was given up".into());
    }
    // SAFETY: IWbemServices::ExecMethod, waited for.
    let output = made("Win32_Process.Create", |at| unsafe {
        services.method::<Exec>(SERVICES_EXEC_METHOD)(
            services.0,
            path.0,
            name.0,
            0,
            null_mut(),
            input.0,
            at,
            null_mut(),
        )
    })?;
    match number(&output, "ReturnValue")? {
        0 => number(&output, "ProcessId"),
        2 => Err("WMI: Win32_Process.Create was refused".into()),
        code => Err(format!("WMI: Win32_Process.Create gave {code}")),
    }
}

fn class(services: &Object, name: &str) -> Result<Object, String> {
    type Get =
        unsafe extern "system" fn(*mut c_void, BSTR, i32, *mut c_void, *mut *mut c_void, *mut *mut c_void) -> HRESULT;
    let path = Text::new(name);
    // SAFETY: IWbemServices::GetObject.
    made(name, |at| unsafe {
        services.method::<Get>(SERVICES_GET_OBJECT)(services.0, path.0, 0, null_mut(), at, null_mut())
    })
}

/// A new instance of `class`.
fn spawn(class: &Object) -> Result<Object, String> {
    type Spawn = unsafe extern "system" fn(*mut c_void, i32, *mut *mut c_void) -> HRESULT;
    // SAFETY: IWbemClassObject::SpawnInstance.
    made("an instance", |at| unsafe { class.method::<Spawn>(OBJECT_SPAWN)(class.0, 0, at) })
}

/// Set a property; the object takes a copy of the value.
fn put(object: &Object, name: &str, kind: u16, value: u64) -> Result<(), String> {
    type Put = unsafe extern "system" fn(*mut c_void, PCWSTR, i32, *const Variant, i32) -> HRESULT;
    let (at, value) = (wide(name), Variant { kind, value, ..Variant::default() });
    // SAFETY: IWbemClassObject::Put with a value of `kind`, alive through it.
    done(name, unsafe { object.method::<Put>(OBJECT_PUT)(object.0, at.as_ptr(), 0, &value, 0) })
}

/// A property that is a number, which needs no freeing.
fn number(object: &Object, name: &str) -> Result<u32, String> {
    type Get = unsafe extern "system" fn(*mut c_void, PCWSTR, i32, *mut Variant, *mut i32, *mut i32) -> HRESULT;
    let (at, mut value) = (wide(name), Variant::default());
    // SAFETY: IWbemClassObject::Get into a VARIANT that is empty.
    done(name, unsafe {
        object.method::<Get>(OBJECT_GET)(object.0, at.as_ptr(), 0, &mut value, null_mut(), null_mut())
    })?;
    if value.kind == VT_I4 {
        Ok(value.value as u32)
    } else {
        Err(format!("WMI: {name} is no number"))
    }
}

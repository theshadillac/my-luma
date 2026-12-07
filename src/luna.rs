//! One bounded LS2 round trip on the platform worker's own GLib context.
//! The hub sees the installed native executable. LSCallFromApplication (the
//! luna-send-pub -a path) instead requires an impersonation privilege we lack.
//! `subscribe_as_app` is the one exception: as root, it holds a subscription
//! through the system bus `luna-send -a`, which may act for an app ID.
use crate::app_subscription::{self, AppSubscription};
use libc::{c_char, c_int, c_ulong, c_void};
use serde_json::Value;
use std::{
    ffi::{CStr, CString},
    panic::{AssertUnwindSafe, catch_unwind},
    process::Command,
    ptr,
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};

const MAX_REPLY: usize = 2 * 1024 * 1024;

// Layout from the NDK's public luna-service2/lunaservice.h.
#[repr(C)]
struct Error {
    code: c_int,
    message: *mut c_char,
    file: *const c_char,
    line: c_int,
    function: *const c_char,
    padding: *mut c_void,
    magic: c_ulong,
}

#[link(name = "luna-service2")]
unsafe extern "C" {
    fn LSErrorInit(error: *mut Error) -> bool;
    fn LSErrorFree(error: *mut Error);
    fn LSRegister(name: *const c_char, handle: *mut *mut c_void, error: *mut Error) -> bool;
    fn LSUnregister(handle: *mut c_void, error: *mut Error) -> bool;
    fn LSGmainContextAttach(handle: *mut c_void, context: *mut c_void, error: *mut Error) -> bool;
    fn LSCallOneReply(
        handle: *mut c_void,
        uri: *const c_char,
        payload: *const c_char,
        callback: extern "C" fn(*mut c_void, *mut c_void, *mut c_void) -> bool,
        userdata: *mut c_void,
        token: *mut c_ulong,
        error: *mut Error,
    ) -> bool;
    fn LSCall(
        handle: *mut c_void,
        uri: *const c_char,
        payload: *const c_char,
        callback: extern "C" fn(*mut c_void, *mut c_void, *mut c_void) -> bool,
        userdata: *mut c_void,
        token: *mut c_ulong,
        error: *mut Error,
    ) -> bool;
    fn LSCallCancel(handle: *mut c_void, token: c_ulong, error: *mut Error) -> bool;
    fn LSMessageGetPayload(message: *mut c_void) -> *const c_char;
}

#[link(name = "glib-2.0")]
unsafe extern "C" {
    fn g_main_context_new() -> *mut c_void;
    fn g_main_context_iteration(context: *mut c_void, may_block: c_int) -> c_int;
    fn g_main_context_unref(context: *mut c_void);
}

impl Error {
    fn new() -> Self {
        // SAFETY: the public error structure is zero-initializable; LS2 then
        // initializes its cookie before any other error API uses it.
        unsafe {
            let mut error = std::mem::zeroed();
            LSErrorInit(&mut error);
            error
        }
    }

    fn describe(&self, stage: &str) -> String {
        let detail = if self.message.is_null() {
            String::new()
        } else {
            // SAFETY: LS2 owns this NUL-terminated string until LSErrorFree.
            unsafe { CStr::from_ptr(self.message) }
                .to_string_lossy()
                .chars()
                .take(240)
                .collect()
        };
        format!("LS2 {stage} failed ({}): {detail}", self.code)
    }
}

impl Drop for Error {
    fn drop(&mut self) {
        // SAFETY: every Error was initialized and is freed exactly once.
        unsafe { LSErrorFree(self) };
    }
}

#[derive(Default)]
struct Reply {
    result: Option<Result<Value, String>>,
}

extern "C" fn receive(_handle: *mut c_void, message: *mut c_void, userdata: *mut c_void) -> bool {
    if message.is_null() || userdata.is_null() {
        return true;
    }
    // SAFETY: LS2 invokes this only while this connection's context is iterated
    // on the worker. The heap slot outlives cancellation/unregistration.
    unsafe {
        let reply = &mut *userdata.cast::<Reply>();
        let payload = LSMessageGetPayload(message);
        reply.result = Some(if payload.is_null() {
            Err("Luna reply has no payload".into())
        } else {
            let size = libc::strnlen(payload, MAX_REPLY + 1);
            if size > MAX_REPLY {
                Err("TV response is too large".into())
            } else {
                let bytes = std::slice::from_raw_parts(payload.cast::<u8>(), size);
                serde_json::from_slice(bytes).map_err(|error| format!("Invalid Luna JSON: {error}"))
            }
        });
    }
    true
}

struct Connection {
    handle: *mut c_void,
    context: *mut c_void,
    reply: Option<Box<Reply>>,
}

impl Connection {
    fn open() -> Result<Self, String> {
        Self::open_named(None)
    }

    /// `name`: a service name the executable's LS2 role allows (sam identifies a registerApp
    /// caller by it); None registers anonymously.
    fn open_named(name: Option<&CStr>) -> Result<Self, String> {
        let mut error = Error::new();
        let mut connection = Self {
            handle: ptr::null_mut(),
            // SAFETY: GLib returns a new context owned by this connection.
            context: unsafe { g_main_context_new() },
            reply: None,
        };
        if connection.context.is_null() {
            return Err("Could not allocate a Luna event context".into());
        }
        // Anonymous registration still authenticates the executable and its LS2
        // role, and avoids colliding with SDL's own app-named registration.
        // SAFETY: output/error pointers are valid; no fake application ID is sent.
        let name = name.map_or(ptr::null(), CStr::as_ptr);
        if !unsafe { LSRegister(name, &mut connection.handle, &mut error) } {
            return Err(error.describe("registration"));
        }
        // SAFETY: the registered handle and private context stay alive together.
        if !unsafe { LSGmainContextAttach(connection.handle, connection.context, &mut error) } {
            return Err(error.describe("context attachment"));
        }
        Ok(connection)
    }

    fn request(&mut self, uri: &str, payload: &Value, timeout: Duration) -> Result<Value, String> {
        let uri = CString::new(uri).map_err(|_| "Invalid Luna URI")?;
        let payload = CString::new(payload.to_string()).map_err(|_| "Invalid Luna payload")?;
        let mut error = Error::new();
        let mut reply = Box::<Reply>::default();
        let userdata = ptr::from_mut(reply.as_mut()).cast();
        self.reply = Some(reply);
        let mut token = 0;
        // SAFETY: strings and the stable reply allocation outlive this request.
        if !unsafe {
            LSCallOneReply(
                self.handle,
                uri.as_ptr(),
                payload.as_ptr(),
                receive,
                userdata,
                &mut token,
                &mut error,
            )
        } {
            return Err(error.describe("call submission"));
        }
        let deadline = Instant::now() + timeout;
        while Instant::now() < deadline {
            // SAFETY: only this worker drives this private context. Iteration is
            // nonblocking, so a missing service cannot hold the UI or this loop.
            unsafe { g_main_context_iteration(self.context, 0) };
            if let Some(result) = self.reply.as_mut().and_then(|reply| reply.result.take()) {
                return result;
            }
            thread::sleep(Duration::from_millis(2));
        }
        let mut cancel_error = Error::new();
        // SAFETY: handle/token belong to this live request. Even a refused cancel
        // leaves its callback allocation alive until unregistering on drop.
        if !unsafe { LSCallCancel(self.handle, token, &mut cancel_error) } {
            eprintln!("{}", cancel_error.describe("timeout cancellation"));
        }
        Err("The TV service timed out".into())
    }
}

impl Drop for Connection {
    fn drop(&mut self) {
        if !self.handle.is_null() {
            let mut error = Error::new();
            // SAFETY: unregister before freeing the context or callback storage.
            if !unsafe { LSUnregister(self.handle, &mut error) } {
                eprintln!("{}", error.describe("unregistration"));
                // A refused unregister can retain the callback. Preserve its
                // context and heap slot rather than leave dangling pointers.
                std::mem::forget(self.reply.take());
                return;
            }
        }
        if !self.context.is_null() {
            // SAFETY: no live LS2 connection can now dispatch on this context.
            unsafe { g_main_context_unref(self.context) };
        }
    }
}

pub fn call(uri: &str, payload: &Value) -> Result<Value, String> {
    call_with_timeout(uri, payload, Duration::from_millis(6500))
}

pub fn call_with_timeout(uri: &str, payload: &Value, timeout: Duration) -> Result<Value, String> {
    Connection::open()?.request(uri, payload, timeout)
}

type Sink = Box<dyn FnMut(Value) + Send>;

extern "C" fn deliver(_handle: *mut c_void, message: *mut c_void, userdata: *mut c_void) -> bool {
    if message.is_null() || userdata.is_null() {
        return true;
    }
    // SAFETY: userdata is the leaked sink of a subscription whose connection lives for the
    // rest of the process, and LS2 calls this only on that subscription's worker thread.
    unsafe {
        let payload = LSMessageGetPayload(message);
        if payload.is_null() {
            return true;
        }
        let size = libc::strnlen(payload, MAX_REPLY + 1);
        if size > MAX_REPLY {
            return true;
        }
        let bytes = std::slice::from_raw_parts(payload.cast::<u8>(), size);
        if let Ok(value) = serde_json::from_slice(bytes) {
            let sink = &mut *userdata.cast::<Sink>();
            // A panic must not unwind into LS2's C frames, which would abort the process.
            if catch_unwind(AssertUnwindSafe(|| sink(value))).is_err() {
                eprintln!("Luna subscription: handler panicked");
            }
        }
    }
    true
}

/// A subscription kept for the life of the process on its own thread and LS2 connection,
/// e.g. sam's registerApp lifecycle events. Each reply goes to `on_message` on that thread.
/// Returns once the service has answered the call: an error if the connection or call fails,
/// the first reply has `returnValue: false`, or no reply comes within `timeout`.
pub fn subscribe(
    name: Option<&str>,
    uri: &str,
    payload: &Value,
    timeout: Duration,
    on_message: impl FnMut(Value) + Send + 'static,
) -> Result<(), String> {
    subscribe_inner(name, uri, payload, timeout, on_message, None)
}

/// A subscribed call followed until it is done, on the calling thread and its own connection,
/// which closes afterwards (an install's progress, say). Each reply goes to `on_message`, which
/// returns `Some(result)` to stop. A reply with `returnValue: false` ends it with that error.
/// Gives up after `timeout`.
pub fn follow(
    uri: &str,
    payload: &Value,
    timeout: Duration,
    mut on_message: impl FnMut(&Value) -> Option<Result<(), String>>,
) -> Result<(), String> {
    let uri = CString::new(uri).map_err(|_| "Invalid Luna URI")?;
    let payload = CString::new(payload.to_string()).map_err(|_| "Invalid Luna payload")?;
    let connection = Connection::open()?;
    let (sender, replies) = mpsc::channel::<Value>();
    let sink: Sink = Box::new(move |value: Value| {
        let _ = sender.send(value);
    });
    // Never freed: LS2 may still hold the callback if unregistering is refused.
    let userdata = Box::into_raw(Box::new(sink));
    let mut error = Error::new();
    let mut token = 0;
    // SAFETY: the strings outlive the call; the sink lives for the rest of the process.
    if !unsafe {
        LSCall(
            connection.handle,
            uri.as_ptr(),
            payload.as_ptr(),
            deliver,
            userdata.cast(),
            &mut token,
            &mut error,
        )
    } {
        return Err(error.describe("call submission"));
    }
    let deadline = Instant::now() + timeout;
    let outcome = loop {
        if Instant::now() >= deadline {
            break Err("The TV service timed out".to_string());
        }
        // SAFETY: only this thread drives this connection's private context.
        unsafe { g_main_context_iteration(connection.context, 0) };
        let mut done = None;
        for value in replies.try_iter() {
            if value.get("returnValue").and_then(Value::as_bool) == Some(false) {
                let text = value
                    .get("errorText")
                    .and_then(Value::as_str)
                    .unwrap_or("The TV refused the request");
                done = Some(Err(text.chars().take(240).collect()));
                break;
            }
            if let Some(result) = on_message(&value) {
                done = Some(result);
                break;
            }
        }
        if let Some(result) = done {
            break result;
        }
        thread::sleep(Duration::from_millis(20));
    };
    let mut cancel_error = Error::new();
    // SAFETY: handle and token belong to this live call; the connection closes on drop.
    if !unsafe { LSCallCancel(connection.handle, token, &mut cancel_error) } {
        eprintln!("{}", cancel_error.describe("subscription cancellation"));
    }
    outcome
}

/// Like `subscribe`, but `on_message` may answer a message with a call (URI and payload) that
/// goes out on the subscription's own connection, so the service sees the answer come from
/// the client that subscribed (tvpower's screen saver requests). The service's reply to the
/// answer is logged.
pub fn subscribe_answering(
    name: Option<&str>,
    uri: &str,
    payload: &Value,
    timeout: Duration,
    mut on_message: impl FnMut(Value) -> Option<(String, Value)> + Send + 'static,
) -> Result<(), String> {
    let (outbox, answers) = mpsc::channel::<(String, Value)>();
    subscribe_inner(
        name,
        uri,
        payload,
        timeout,
        move |value| {
            if let Some(answer) = on_message(value) {
                let _ = outbox.send(answer);
            }
        },
        Some(answers),
    )
}

extern "C" fn log_answer(
    _handle: *mut c_void,
    message: *mut c_void,
    _userdata: *mut c_void,
) -> bool {
    if message.is_null() {
        return true;
    }
    // SAFETY: LS2 passes a live message for the duration of this callback.
    unsafe {
        let payload = LSMessageGetPayload(message);
        if !payload.is_null() {
            let size = libc::strnlen(payload, 400);
            let bytes = std::slice::from_raw_parts(payload.cast::<u8>(), size);
            eprintln!("Luna answer replied: {}", String::from_utf8_lossy(bytes));
        }
    }
    true
}

fn subscribe_inner(
    name: Option<&str>,
    uri: &str,
    payload: &Value,
    timeout: Duration,
    mut on_message: impl FnMut(Value) + Send + 'static,
    answers: Option<mpsc::Receiver<(String, Value)>>,
) -> Result<(), String> {
    let name = name
        .map(CString::new)
        .transpose()
        .map_err(|_| "Invalid Luna service name")?;
    let uri = CString::new(uri).map_err(|_| "Invalid Luna URI")?;
    let payload = CString::new(payload.to_string()).map_err(|_| "Invalid Luna payload")?;
    let (started, handshake) = mpsc::sync_channel::<Result<(), String>>(1);
    let mut first = Some(started.clone());
    let sink: Sink = Box::new(move |value: Value| {
        if let Some(started) = first.take() {
            let result = if value.get("returnValue").and_then(Value::as_bool) == Some(false) {
                Err(format!("Luna subscription refused: {value}"))
            } else {
                Ok(())
            };
            let _ = started.send(result);
        }
        on_message(value);
    });
    thread::Builder::new()
        .name("luna-subscription".into())
        .spawn(move || {
            let connection = match Connection::open_named(name.as_deref()) {
                Ok(connection) => connection,
                Err(error) => {
                    return drop(started.send(Err(format!("Luna subscription: {error}"))));
                }
            };
            let userdata = Box::into_raw(Box::new(sink));
            let mut error = Error::new();
            let mut token = 0;
            // SAFETY: strings outlive the call; once submitted, the sink is never freed.
            if !unsafe {
                LSCall(
                    connection.handle,
                    uri.as_ptr(),
                    payload.as_ptr(),
                    deliver,
                    userdata.cast(),
                    &mut token,
                    &mut error,
                )
            } {
                // SAFETY: a refused call never registered the callback, so nothing else holds it.
                drop(unsafe { Box::from_raw(userdata) });
                let message = format!("Luna subscription: {}", error.describe("call submission"));
                return drop(started.send(Err(message)));
            }
            drop(started);
            loop {
                // SAFETY: this thread alone drives the connection's private context.
                unsafe { g_main_context_iteration(connection.context, 1) };
                // Answers the handler asked for go out on this same connection.
                for (uri, payload) in answers.iter().flat_map(|answers| answers.try_iter()) {
                    let (Ok(uri), Ok(payload)) =
                        (CString::new(uri), CString::new(payload.to_string()))
                    else {
                        continue;
                    };
                    let mut error = Error::new();
                    let mut token = 0;
                    // SAFETY: the strings outlive the call; the reply callback needs no data.
                    if !unsafe {
                        LSCallOneReply(
                            connection.handle,
                            uri.as_ptr(),
                            payload.as_ptr(),
                            log_answer,
                            ptr::null_mut(),
                            &mut token,
                            &mut error,
                        )
                    } {
                        eprintln!("Luna answer: {}", error.describe("call submission"));
                    }
                }
            }
        })
        .map_err(|error| error.to_string())?;
    match handshake.recv_timeout(timeout) {
        Ok(result) => result,
        Err(mpsc::RecvTimeoutError::Timeout) => Err("Luna subscription: no reply".into()),
        Err(mpsc::RecvTimeoutError::Disconnected) => Err("Luna subscription ended".into()),
    }
}

/// Like `subscribe`, but the call is made as `app_id` by a root `luna-send -a` child, which the
/// system bus lets act for an app. For a Home manifest staged under LG's app-ID based role
/// (webOS 10/11), where Luma's own connection cannot be that app. Requires root. Does not wait
/// for the service; see `app_subscription::subscribe` for how replies and failures are reported.
pub fn subscribe_as_app(
    app_id: &str,
    uri: &str,
    payload: &Value,
    timeout: Duration,
    on_message: impl FnMut(Value) + Send + 'static,
    on_end: impl FnOnce(bool) + Send + 'static,
) -> Result<AppSubscription, String> {
    let mut command = Command::new("/usr/bin/luna-send");
    command.args(["-a", app_id, "-i", uri, &payload.to_string()]);
    app_subscription::subscribe(
        command,
        timeout,
        on_message,
        on_end,
        app_subscription::spawn_thread,
    )
}

use gtk::glib;
use gtk::prelude::*;
use gtk4 as gtk;

use std::ffi::{CStr, CString, c_char};
use std::ptr;

enum BloodStore {}

#[link(name = "bloody_board_core")]
unsafe extern "C" {
    fn bloody_board_core_abi_version() -> u32;
    fn bloody_board_core_open(
        location: *const c_char,
        error: *mut *const c_char,
    ) -> *mut BloodStore;
    fn bloody_board_core_call(
        store: *const BloodStore,
        method: *const c_char,
        arguments_json: *const c_char,
    ) -> *const c_char;
    fn bloody_board_core_close(store: *mut BloodStore);
    fn bloody_board_core_string_free(text: *const c_char);
    fn blood_last_trap_code() -> i32;
    fn blood_last_trap_msg() -> *const c_char;
}

struct Bridge {
    handle: *mut BloodStore,
}

impl Bridge {
    fn open(location: &str) -> Result<Self, String> {
        let location = CString::new(location)
            .map_err(|_| "The store location contains a NUL byte.".to_string())?;
        let mut error = ptr::null();
        let handle = unsafe { bloody_board_core_open(location.as_ptr(), &mut error) };
        if handle.is_null() {
            return Err(unsafe { take_error(error) }
                .unwrap_or_else(|| "The Blood core could not be opened.".to_string()));
        }
        if !error.is_null() {
            // A successful open does not normally return an error, but do not leak one if a
            // future adapter does so.
            unsafe { bloody_board_core_string_free(error) };
        }
        Ok(Self { handle })
    }

    fn call(&self, method: &str, arguments: Option<&str>) -> Result<String, String> {
        let method =
            CString::new(method).map_err(|_| "The method contains a NUL byte.".to_string())?;
        let arguments = arguments
            .map(CString::new)
            .transpose()
            .map_err(|_| "The arguments contain a NUL byte.".to_string())?;
        let arguments_ptr = arguments
            .as_ref()
            .map_or(ptr::null(), |value| value.as_ptr());
        let answer = unsafe { bloody_board_core_call(self.handle, method.as_ptr(), arguments_ptr) };
        if answer.is_null() {
            let trap = unsafe { blood_last_trap_code() };
            let message = if trap == 0 {
                "The Blood core returned no response.".to_string()
            } else {
                let detail = unsafe { blood_last_trap_msg() };
                if detail.is_null() {
                    format!("The Blood core trapped with code {trap}.")
                } else {
                    format!(
                        "The Blood core trapped: {}",
                        unsafe { CStr::from_ptr(detail) }.to_string_lossy()
                    )
                }
            };
            return Err(message);
        }
        let text = unsafe { CStr::from_ptr(answer) }
            .to_string_lossy()
            .into_owned();
        unsafe { bloody_board_core_string_free(answer) };
        if text.starts_with("{\"error\":") {
            Err(text)
        } else {
            Ok(text)
        }
    }
}

impl Drop for Bridge {
    fn drop(&mut self) {
        unsafe { bloody_board_core_close(self.handle) };
    }
}

unsafe fn take_error(error: *const c_char) -> Option<String> {
    if error.is_null() {
        return None;
    }
    let text = unsafe { CStr::from_ptr(error) }
        .to_string_lossy()
        .into_owned();
    unsafe { bloody_board_core_string_free(error) };
    Some(text)
}

fn main() -> glib::ExitCode {
    if std::env::var_os("GSK_RENDERER").is_none() {
        // The skeleton uses flat text and needs no GPU renderer.
        unsafe { std::env::set_var("GSK_RENDERER", "cairo") };
    }

    let application = gtk::Application::builder()
        .application_id("io.github.doflip.BloodyBoard.Skeleton")
        .build();
    let bridge = Bridge::open("");
    application.connect_activate(move |application| {
        if let Some(window) = application.active_window() {
            window.present();
            return;
        }

        let window = gtk::ApplicationWindow::builder()
            .application(application)
            .title("Bloody Board — Blood core skeleton")
            .default_width(480)
            .default_height(240)
            .build();
        let version = unsafe { bloody_board_core_abi_version() };
        let message = match &bridge {
            Ok(store) => match store.call("data_version", None) {
                Ok(answer) => format!("Blood core connected (ABI {version})\n{answer}"),
                Err(error) => format!("Blood core error: {error}"),
            },
            Err(error) => format!("Blood core error: {error}"),
        };
        let label = gtk::Label::builder().label(message).build();
        window.set_child(Some(&label));
        window.present();
    });
    application.run_with_args::<&str>(&[])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bridge_round_trip_and_error_envelopes() {
        assert_eq!(unsafe { bloody_board_core_abi_version() }, 1);
        let bridge = Bridge::open("").expect("open in-memory core");
        let created = bridge
            .call("create_project", Some(r#"{"name":"Website"}"#))
            .expect("create project");
        assert!(created.contains(r#""key":"WEB""#), "{created}");
        let projects = bridge
            .call("projects", Some(r#"{"include_archived":false}"#))
            .expect("list projects");
        assert!(projects.contains("Website"), "{projects}");
        let other = Bridge::open("").expect("open independent core");
        let empty = other
            .call("projects", Some(r#"{"include_archived":false}"#))
            .expect("list independent projects");
        assert!(!empty.contains("Website"), "{empty}");
        let preview = bridge
            .call("suggest_project_key", Some(r#"{"name":"Website"}"#))
            .expect("preview key");
        assert!(preview.contains("WEB2"), "{preview}");
        let version = bridge.call("data_version", None).expect("data version");
        assert!(version.contains(r#""ok":1"#), "{version}");

        let unknown = bridge.call("not_a_method", None).unwrap_err();
        assert!(unknown.contains("bad_call"), "{unknown}");
        let malformed = bridge.call("projects", Some("{not json")).unwrap_err();
        assert!(malformed.contains("bad_call"), "{malformed}");
        let unsupported = bridge
            .call("task_history", Some(r#"{"task_id":"task-1"}"#))
            .unwrap_err();
        assert!(unsupported.contains("unsupported"), "{unsupported}");
    }

    #[test]
    fn null_and_closed_handles_return_errors_without_traps() {
        let bridge = Bridge::open("").expect("open in-memory core");
        let handle = bridge.handle;
        drop(bridge);
        let method = CString::new("data_version").unwrap();
        let answer = unsafe { bloody_board_core_call(handle, method.as_ptr(), ptr::null()) };
        assert!(!answer.is_null());
        let text = unsafe { CStr::from_ptr(answer) }
            .to_string_lossy()
            .into_owned();
        unsafe { bloody_board_core_string_free(answer) };
        assert!(text.contains("bad_call"), "{text}");
        assert_eq!(unsafe { blood_last_trap_code() }, 0);

        let answer = unsafe { bloody_board_core_call(ptr::null(), method.as_ptr(), ptr::null()) };
        assert!(!answer.is_null());
        let text = unsafe { CStr::from_ptr(answer) }
            .to_string_lossy()
            .into_owned();
        unsafe { bloody_board_core_string_free(answer) };
        assert!(text.contains("bad_call"), "{text}");
        unsafe {
            bloody_board_core_close(ptr::null_mut());
            bloody_board_core_string_free(ptr::null());
        }
    }

    #[test]
    fn null_location_returns_an_owned_error() {
        let mut error = ptr::null();
        let handle = unsafe { bloody_board_core_open(ptr::null(), &mut error) };
        assert!(handle.is_null());
        let message = unsafe { take_error(error) }.expect("owned open error");
        assert!(!message.is_empty());
        assert_eq!(unsafe { blood_last_trap_code() }, 0);
    }
}

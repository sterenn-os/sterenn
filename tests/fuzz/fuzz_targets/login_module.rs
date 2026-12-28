// The login module (pam_parental.rs): the account and the way in that libpam
// gives it, as someone typed them, and what the parental controls' check
// printed. A refusal always refuses and shows what the check said, on one
// line, and no name typed reads the rules of another account
#![no_main]
#![allow(dead_code)]

#[path = "../../../build_files/first_steps/src/pam_parental.rs"]
mod pam_parental;

use std::cell::RefCell;
use std::ffi::{CStr, CString, c_char, c_int, c_void};

use sterenn_core::host::Host;
use sterenn_core::login_sessions::is_text_login;
use sterenn_core::parental_rules::Rules;

const SUCCESS: c_int = 0;
const PERM_DENIED: c_int = 6;
const ITEM_SERVICE: c_int = 1;
const ERROR_MESSAGE: c_int = 3;

/// libpam's handle: what it knows of the login, and what the screen shows
struct Login {
    user: CString,
    service: CString,
    shown: RefCell<Vec<String>>,
}

// libpam's functions. The last two take a format and more in C: the module
// gives "%s" and one text
#[unsafe(no_mangle)]
extern "C" fn pam_get_user(login: &Login, user: &mut *const c_char, _: *const c_char) -> c_int {
    *user = login.user.as_ptr();
    SUCCESS
}

#[unsafe(no_mangle)]
extern "C" fn pam_get_item(login: &Login, item: c_int, value: &mut *const c_void) -> c_int {
    assert_eq!(item, ITEM_SERVICE);
    *value = login.service.as_ptr().cast();
    SUCCESS
}

#[unsafe(no_mangle)]
unsafe extern "C" fn pam_prompt(
    login: &Login,
    style: c_int,
    answer: *mut *mut c_char,
    format: *const c_char,
    text: *const c_char,
) -> c_int {
    assert!(style == ERROR_MESSAGE && answer.is_null());
    // SAFETY: the module's own texts, as C reads them
    let (format, text) = unsafe { (CStr::from_ptr(format), CStr::from_ptr(text)) };
    assert_eq!(format, c"%s");
    login
        .shown
        .borrow_mut()
        .push(text.to_str().expect("not text").to_owned());
    SUCCESS
}

#[unsafe(no_mangle)]
unsafe extern "C" fn pam_syslog(_: &Login, _: c_int, format: *const c_char, text: *const c_char) {
    // SAFETY: as above
    let (format, text) = unsafe { (CStr::from_ptr(format), CStr::from_ptr(text)) };
    assert!(format == c"%s" && text.to_bytes().starts_with(b"login refused for "));
}

libfuzzer_sys::fuzz_target!(|data: &[u8]| {
    thread_local! {
        static HOST: Host = {
            let host = Host::new("fuzz-login-module");
            host.write("/var/lib/sterenn/parental-rules/lea.json", &Rules::default().to_json());
            // (what a name with a path in it could reach)
            host.write("/var/lib/sterenn/other.json", &Rules::default().to_json());
            host
        };
    }
    // The account, then the way in, each on a line. The rest is what the
    // check printed
    let mut parts = data.splitn(3, |byte| *byte == b'\n');
    let mut typed = || {
        let bytes = parts.next().unwrap_or_default();
        CString::new(bytes.split(|byte| *byte == 0).next().unwrap()).unwrap()
    };
    let login = Login {
        user: typed(),
        service: typed(),
        shown: RefCell::default(),
    };
    let printed = parts.next();
    HOST.with(|_| {
        let answer = unsafe {
            pam_parental::account((&raw const login).cast_mut().cast(), |user, service| {
                assert_eq!(
                    Rules::load(user).is_some(),
                    user == "lea",
                    "the rules of {user}"
                );
                is_text_login(service);
                printed.map(pam_parental::on_one_line)
            })
        };
        let shown = login.shown.borrow();
        match printed.map(pam_parental::on_one_line) {
            None => assert!(answer == SUCCESS && shown.is_empty()),
            Some(reason) => {
                assert_eq!(answer, PERM_DENIED);
                assert!(shown.len() == 1 || reason.replace('\0', "").is_empty());
                assert!(shown.iter().all(|text| !text.contains('\n')));
            }
        }
    });
});

//! Help > Check for updates: asks GitHub for Math Notebook's releases and says whether a newer
//! version is out. It only tells, and offers to open the download page; it never downloads or
//! installs anything.
//!
//! - It reads the whole list of releases, not GitHub's "latest": "latest" never gives a
//!   pre-release, so a beta user would not hear of the next beta (docs/PUBLISHING-PLAN.md, 14).
//! - Version numbers are compared number by number, so 0.10.0 is newer than 0.9.2 (as text it
//!   would not be). The same rule as 0.8.2.2's check (desktop/main.cjs, isNewer).
//! - The program goes online only here: when the user asks, or at start when "Check for a newer
//!   version when Math Notebook starts" is on (off at first). It sends GitHub nothing but the
//!   question and the name "Math-Notebook".
//! - It runs on a thread of its own, so the window never waits for the network.
//!
//! How fast: one request of about 30 to 100 KB (30 releases with their notes); usually under a
//! second. Windows' own internet client (WinHTTP) makes the request, so Windows' certificates,
//! proxy settings and secure connection are used, and the program carries no library for it.

/// GitHub's list of the repository's releases, newest first (30 at most).
pub const RELEASES_API_HOST: &str = "api.github.com";
pub const RELEASES_API_PATH: &str = "/repos/ahemyaz06/math-notebook/releases?per_page=30";
/// Where people download Math Notebook.
pub const RELEASES_PAGE: &str = "https://github.com/ahemyaz06/math-notebook/releases";

/// A release newer than this program.
#[derive(Clone, Debug, PartialEq)]
pub struct Release {
    /// Its number, without the "v" of the tag ("0.9.2").
    pub version: String,
    /// Its page on GitHub (always an address on github.com).
    pub page: String,
}

/// What a check found.
#[derive(Clone, Debug, PartialEq)]
pub enum Outcome {
    Newer(Release),
    Newest,
    /// It could not be checked, and why, in words for the user.
    Failed(String),
}

/// Whether version `a` is newer than `b`, number by number ("v0.10.0" > "0.9.2"; "0.9.1" is not
/// newer than "0.9.1.0").
pub fn is_newer(a: &str, b: &str) -> bool {
    let nums = |v: &str| -> Vec<u64> { v.trim().trim_start_matches(['v', 'V']).split(['.', '-']).map(|n| n.parse().unwrap_or(0)).collect() };
    let (a, b) = (nums(a), nums(b));
    for i in 0..a.len().max(b.len()) {
        let (x, y) = (a.get(i).copied().unwrap_or(0), b.get(i).copied().unwrap_or(0));
        if x != y {
            return x > y;
        }
    }
    false
}

/// The newest release in GitHub's answer (a JSON list of releases). Drafts are left out;
/// pre-releases count, since 0.9 is a beta.
pub fn newest(json: &str) -> Result<Option<Release>, String> {
    let list: serde_json::Value = serde_json::from_str(json).map_err(|_| "GitHub's answer could not be read.".to_string())?;
    let list = list.as_array().ok_or("GitHub's answer could not be read.")?;
    let mut best: Option<Release> = None;
    for r in list {
        if r.get("draft").and_then(|d| d.as_bool()) == Some(true) {
            continue;
        }
        let Some(tag) = r.get("tag_name").and_then(|t| t.as_str()) else { continue };
        let version = tag.trim_start_matches(['v', 'V']).to_string();
        if version.is_empty() || !version.starts_with(|c: char| c.is_ascii_digit()) {
            continue;
        }
        if best.as_ref().is_none_or(|b| is_newer(&version, &b.version)) {
            // only a page on github.com is opened; anything else gives the releases page
            let page = r.get("html_url").and_then(|u| u.as_str()).filter(|u| u.starts_with("https://github.com/")).unwrap_or(RELEASES_PAGE).to_string();
            best = Some(Release { version, page });
        }
    }
    Ok(best)
}

/// Checks GitHub (or, for tests, `MATH_NOTEBOOK_UPDATE_FILE`: a file holding an answer as
/// GitHub gives it) against this program's version.
pub fn check(current: &str) -> Outcome {
    let answer = match std::env::var_os("MATH_NOTEBOOK_UPDATE_FILE") {
        Some(file) => std::fs::read_to_string(file).map_err(|e| e.to_string()),
        None => fetch(RELEASES_API_HOST, RELEASES_API_PATH),
    };
    match answer.and_then(|json| newest(&json)) {
        Ok(Some(r)) if is_newer(&r.version, current) => Outcome::Newer(r),
        Ok(_) => Outcome::Newest,
        Err(why) => Outcome::Failed(why),
    }
}

/// An HTTPS GET with Windows' own client (WinHTTP). Waits 10 seconds at most to connect and 15
/// for the answer.
#[cfg(windows)]
fn fetch(host: &str, path: &str) -> Result<String, String> {
    use std::ffi::c_void;
    use windows_sys::Win32::Networking::WinHttp::*;
    let wide = |s: &str| -> Vec<u16> { s.encode_utf16().chain(Some(0)).collect() };
    /// Closes a WinHTTP handle when it goes out of scope.
    struct Handle(*mut c_void);
    impl Drop for Handle {
        fn drop(&mut self) {
            if !self.0.is_null() {
                unsafe { WinHttpCloseHandle(self.0) };
            }
        }
    }
    let offline = || "GitHub could not be reached. Is this computer online?".to_string();
    unsafe {
        let agent = wide("Math-Notebook");
        let session = Handle(WinHttpOpen(agent.as_ptr(), WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, std::ptr::null(), std::ptr::null(), 0));
        if session.0.is_null() {
            return Err(offline());
        }
        WinHttpSetTimeouts(session.0, 10_000, 10_000, 15_000, 15_000);
        let host = wide(host);
        let connect = Handle(WinHttpConnect(session.0, host.as_ptr(), INTERNET_DEFAULT_HTTPS_PORT, 0));
        if connect.0.is_null() {
            return Err(offline());
        }
        let (verb, path) = (wide("GET"), wide(path));
        let request = Handle(WinHttpOpenRequest(connect.0, verb.as_ptr(), path.as_ptr(), std::ptr::null(), std::ptr::null(), std::ptr::null(), WINHTTP_FLAG_SECURE));
        if request.0.is_null() {
            return Err(offline());
        }
        let headers = wide("Accept: application/vnd.github+json\r\nX-GitHub-Api-Version: 2022-11-28\r\n");
        if WinHttpSendRequest(request.0, headers.as_ptr(), u32::MAX, std::ptr::null(), 0, 0, 0) == 0 || WinHttpReceiveResponse(request.0, std::ptr::null_mut()) == 0 {
            return Err(offline());
        }
        let mut status: u32 = 0;
        let mut size = std::mem::size_of::<u32>() as u32;
        WinHttpQueryHeaders(request.0, WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER, std::ptr::null(), &mut status as *mut u32 as *mut c_void, &mut size, std::ptr::null_mut());
        if status == 403 || status == 429 {
            return Err("GitHub says to wait a while before asking again.".into());
        }
        if status != 200 {
            return Err(format!("GitHub answered {status}."));
        }
        let mut body = Vec::new();
        loop {
            let mut available: u32 = 0;
            if WinHttpQueryDataAvailable(request.0, &mut available) == 0 {
                return Err(offline());
            }
            if available == 0 {
                break;
            }
            let start = body.len();
            body.resize(start + available as usize, 0u8);
            let mut read: u32 = 0;
            if WinHttpReadData(request.0, body[start..].as_mut_ptr() as *mut c_void, available, &mut read) == 0 {
                return Err(offline());
            }
            body.truncate(start + read as usize);
            if body.len() > 5_000_000 {
                return Err("GitHub's answer was too long.".into());
            }
        }
        String::from_utf8(body).map_err(|_| "GitHub's answer could not be read.".into())
    }
}

#[cfg(not(windows))]
fn fetch(_host: &str, _path: &str) -> Result<String, String> {
    Err("Checking for updates works on Windows only.".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_compare_number_by_number() {
        assert!(is_newer("0.9.2", "0.9.1"));
        assert!(is_newer("v0.10.0", "0.9.2")); // as text, "0.10" < "0.9"
        assert!(is_newer("1.0", "0.9.9"));
        assert!(!is_newer("0.9.1", "0.9.1"));
        assert!(!is_newer("0.9.1", "0.9.1.0"));
        assert!(!is_newer("0.8.2.2", "0.9.1"));
        assert!(is_newer("0.9.1.1", "0.9.1"));
    }

    #[test]
    fn the_newest_release_is_found() {
        let json = r#"[
            {"tag_name": "v0.9.5", "draft": true, "html_url": "https://github.com/x/y/releases/tag/v0.9.5"},
            {"tag_name": "v0.9.0", "draft": false, "prerelease": false, "html_url": "https://github.com/x/y/releases/tag/v0.9.0"},
            {"tag_name": "v0.10.0", "draft": false, "prerelease": true, "html_url": "https://github.com/x/y/releases/tag/v0.10.0"},
            {"tag_name": "v0.8.2.2", "draft": false, "html_url": "https://github.com/x/y/releases/tag/v0.8.2.2"},
            {"tag_name": "models-7", "draft": false, "html_url": "https://github.com/x/y/releases/tag/models-7"}
        ]"#;
        // the draft is left out; a pre-release counts; a tag that is not a number is skipped
        let r = newest(json).unwrap().unwrap();
        assert_eq!(r, Release { version: "0.10.0".into(), page: "https://github.com/x/y/releases/tag/v0.10.0".into() });
        // a page that is not on github.com is not opened
        let r = newest(r#"[{"tag_name": "v1.0", "html_url": "https://example.com/bad"}]"#).unwrap().unwrap();
        assert_eq!(r.page, RELEASES_PAGE);
        assert_eq!(newest("[]").unwrap(), None);
        assert!(newest("not json").is_err());
    }
}

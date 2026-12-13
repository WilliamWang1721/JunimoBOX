//! Keep typed GitHub transport timeouts distinct from HTTP, parsing, and local
//! install failures. Do not classify a server's text or an error's Display.

use std::{error::Error, fmt, io};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Failure {
    Timeout,
    Other(String),
}

impl From<String> for Failure {
    fn from(message: String) -> Self { Self::Other(message) }
}

impl From<&str> for Failure {
    fn from(message: &str) -> Self { Self::Other(message.to_owned()) }
}

impl Failure {
    pub fn is_timeout(&self) -> bool { matches!(self, Self::Timeout) }

    pub fn user_message(self) -> String {
        match self {
            Self::Timeout => crate::i18n::localize_str("GitHub 响应超时。请检查网络连接后重试。").into_owned(),
            Self::Other(message) => message,
        }
    }
}

pub fn request_error(operation: &'static str, detail: impl fmt::Display, error: ureq::Error) -> Failure {
    if let ureq::Error::Transport(transport) = &error {
        if let Some(timeout) = io_timeout(transport) {
            record_timeout(operation, timeout);
            return Failure::Timeout;
        }
    }
    Failure::Other(format!("{detail}: {error}"))
}

pub fn response_error(operation: &'static str, detail: impl fmt::Display, error: io::Error) -> Failure {
    if let Some(timeout) = io_timeout(&error) {
        record_timeout(operation, timeout);
        Failure::Timeout
    } else {
        Failure::Other(format!("{detail}: {error}"))
    }
}

fn io_timeout<'a>(mut error: &'a (dyn Error + 'static)) -> Option<&'a io::Error> {
    loop {
        if let Some(io_error) = error.downcast_ref::<io::Error>() {
            if io_error.kind() == io::ErrorKind::TimedOut {
                return Some(io_error);
            }
        }
        error = error.source()?;
    }
}

fn record_timeout(operation: &'static str, error: &io::Error) {
    // A ureq error's normal display can contain temporary signed asset URLs.
    // Keep the stage, typed source and OS code for diagnosis, not those URLs.
    crate::app_log::log_error("GITHUB", format!("{operation}: I/O timeout (OS code: {:?})", error.raw_os_error()));
}

/// /releases/latest can return 404 when the project only has prereleases.
/// Authentication, throttling, timeouts, and other failures must surface.
pub fn use_release_list_fallback(error: &ureq::Error) -> bool {
    matches!(error, ureq::Error::Status(404, _))
}

pub fn is_official_download(input: &str) -> bool {
    let Some(host) = input.trim().strip_prefix("https://").and_then(|url| url.split('/').next())
    else { return false };
    ["github.com", "api.github.com", "codeload.github.com", "release-assets.githubusercontent.com",
        "objects.githubusercontent.com"].iter().any(|expected| host.eq_ignore_ascii_case(expected))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn github_timeout_banner_is_localized_and_not_general_error_rewriting() {
        crate::i18n::set_active_lang(crate::i18n::AppLang::En);
        let message = Failure::Timeout.user_message();
        assert_eq!(message, "GitHub took too long to respond. Check your connection and try again.");
        let fallback = "GitHub 响应超时。请检查网络连接后重试。";
        for language in crate::i18n::AppLang::all().into_iter().filter(|lang| !lang.is_chinese()) {
            crate::i18n::set_active_lang(language);
            let localized = Failure::Timeout.user_message();
            assert!(localized.contains("GitHub") && localized != fallback, "{language:?}");
        }
        let raw = "HTTP 403 (timed out reading response)";
        assert_eq!(Failure::Other(raw.into()).user_message(), raw);
    }

    #[test]
    fn only_typed_timeouts_qualify_and_only_404_allows_prerelease_fallback() {
        let typed = io::Error::new(io::ErrorKind::TimedOut, "operation stopped");
        assert!(io_timeout(&typed).is_some());
        let malformed = io::Error::new(io::ErrorKind::InvalidData, "timed out reading response");
        assert!(io_timeout(&malformed).is_none());
        let transport = ureq::Error::from(typed);
        assert!(io_timeout(&transport).is_some(), "ureq keeps the typed transport cause");
        assert!(!use_release_list_fallback(&transport));

        for status in [401, 403, 404, 429, 500, 504] {
            let response = ureq::Response::new(status, "fixture", "").unwrap();
            let failure = ureq::Error::from(response);
            assert_eq!(use_release_list_fallback(&failure), status == 404);
            let reported = request_error("test", "failed", failure);
            assert!(!reported.is_timeout());
            assert!(reported.user_message().contains(&status.to_string()));
        }
    }

    fn stalled_response<T>(prefix: &'static [u8], read: impl FnOnce(ureq::Request) -> T) -> T {
        use std::{io::Write, net::TcpListener, sync::mpsc, time::Duration};

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let (done, finish) = mpsc::channel();
        let server = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            stream.write_all(prefix).unwrap();
            // Keep the stream open until the client's deadline expires; EOF
            // would be an incomplete response, not a network timeout.
            let _ = finish.recv_timeout(Duration::from_secs(3));
        });

        let request = ureq::AgentBuilder::new().try_proxy_from_env(false)
            .timeout_connect(Duration::from_secs(1)).timeout_read(Duration::from_millis(150))
            .build().get(&format!("http://{addr}/fixture"));
        let result = read(request);
        let _ = done.send(());
        server.join().unwrap();
        result
    }

    #[test]
    fn github_request_timeout_before_headers_keeps_a_typed_transport_cause() {
        let error = stalled_response(b"", |request| request.call()).unwrap_err();
        assert!(matches!(&error, ureq::Error::Transport(_)));
        let timeout = io_timeout(&error).unwrap();
        #[cfg(unix)]
        assert!(timeout.to_string().contains("timed out reading response"));
        assert!(!use_release_list_fallback(&error));
    }

    #[test]
    fn github_json_read_timeout_retains_io_kind_on_a_stalled_loopback_response() {
        let stalled_json = b"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: 32\r\nConnection: close\r\n\r\n{";
        let result = stalled_response(stalled_json, |request| {
            request.call().expect("response headers").into_json::<serde_json::Value>()
        });
        let error = result.unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::TimedOut);
        #[cfg(unix)]
        assert!(error.to_string().contains("timed out reading response"));
    }

    #[test]
    fn only_official_https_hosts_map_direct_download_timeouts() {
        assert!(is_official_download("https://github.com/owner/repo"));
        assert!(is_official_download("https://release-assets.githubusercontent.com/asset?token=example"));
        assert!(!is_official_download("https://github.com.example.test/owner/repo"));
        assert!(!is_official_download("https://github.com@example.test/owner/repo"));
        assert!(!is_official_download("https://example.test/github.com/a/b"));
        assert!(!is_official_download("http://github.com/owner/repo"));
    }
}

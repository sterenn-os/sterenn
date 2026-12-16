// The engine's requests, through the system's libcurl: one asks a site for
// a file, or a part of it, and hands the bytes on. The redirects are
// followed here, one by one, so that each is checked: http and https only,
// never from https back to http, at most ten. Encryption is always
// checked with the system's certificates; nothing turns that off.

use curl::easy::{Easy, List};
use std::time::Duration;

/// How the engine names itself to the sites
const AGENT: &str = "SterennDownloads/1.0";
const MOST_REDIRECTS: usize = 10;

/// What a site answered
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Answer {
    pub code: u32,
    /// The link once redirected
    pub url: String,
    /// The whole file's size: Content-Range's total, else Content-Length
    pub total: Option<u64>,
    /// Content-Range's first byte (206)
    pub from: Option<u64>,
    pub length: Option<u64>,
    pub etag: String,
    pub modified: String,
    pub mime: String,
    pub disposition: String,
    /// The body was cut short on purpose (the probe, or a stop)
    pub cut: bool,
}

impl Answer {
    /// What tells that the file did not change: a strong ETag, else the
    /// date it was changed (a weak ETag is not allowed by If-Range)
    pub fn validator(&self) -> String {
        if !self.etag.is_empty() && !self.etag.starts_with("W/") {
            self.etag.clone()
        } else {
            self.modified.clone()
        }
    }

    fn header(&mut self, line: &[u8]) {
        let line = String::from_utf8_lossy(line);
        let line = line.trim_end();
        if line.starts_with("HTTP/") {
            // A new answer (after a 100 Continue, or a redirect)
            let url = std::mem::take(&mut self.url);
            *self = Answer::default();
            self.url = url;
            self.code = line
                .split(' ')
                .nth(1)
                .and_then(|code| code.parse().ok())
                .unwrap_or(0);
            return;
        }
        let Some((name, value)) = line.split_once(':') else {
            return;
        };
        let value = value.trim();
        match name.trim().to_ascii_lowercase().as_str() {
            "content-length" => self.length = value.parse().ok(),
            "content-range" => {
                // bytes 100-199/1000
                let range = value.strip_prefix("bytes ").unwrap_or("");
                if let Some((span, total)) = range.split_once('/') {
                    self.total = total.parse().ok();
                    self.from = span.split('-').next().and_then(|from| from.parse().ok());
                }
            }
            "etag" => self.etag = value.to_owned(),
            "last-modified" => self.modified = value.to_owned(),
            "content-type" => self.mime = value.to_owned(),
            "content-disposition" => self.disposition = value.to_owned(),
            _ => {}
        }
    }
}

/// Why a request did not give the file
#[derive(Debug, PartialEq)]
pub enum Failure {
    /// No network, the site did not answer, or the connection dropped:
    /// worth trying again a bit later
    Offline,
    /// The site answered with an error that may pass (429, 5xx)
    Busy(u32),
    /// 404, 410
    Missing,
    /// 401, 403
    Denied,
    /// The encryption could not be checked, or a redirect left https
    Insecure,
    /// Not http or https, or a link that is not one
    Link,
    TooManyRedirects,
    /// The file on the site is no longer the one started (a 200 where a
    /// part was asked, another total size): start again from zero
    Changed,
    /// Writing to the disk failed
    Disk(std::io::ErrorKind),
    /// Stopped by the engine (pause, stop, the session ends)
    Stopped,
    /// The link gives a web page, not a file
    Page,
    /// Not enough room on the disk
    Full,
    Other(u32),
    /// A video of a web page: what the video tool said (downloads_video.rs)
    Problem(sterenn_core::downloads_list::Problem),
    /// The site asked to slow down: again after these seconds
    Slow(u64),
    /// The video tool was updated: the line starts again
    Updated,
}

/// What the body's receiver says after each block
pub enum Take {
    More,
    /// Enough: the probe, or the engine stops
    Enough,
    Fail(Failure),
}

/// Bytes asked: from a byte to another (included), or to the end
#[derive(Clone, Copy)]
pub struct Range {
    pub from: u64,
    pub to: Option<u64>,
}

fn scheme(link: &str) -> String {
    link.split_once("://")
        .map(|(scheme, _)| scheme.to_ascii_lowercase())
        .unwrap_or_default()
}

fn handle() -> Result<Easy, curl::Error> {
    let mut easy = Easy::new();
    // Threads of their own: no signals (CURLOPT_NOSIGNAL)
    easy.signal(false)?;
    easy.follow_location(false)?;
    easy.useragent(AGENT)?;
    easy.connect_timeout(Duration::from_secs(30))?;
    // Less than a byte a second for a minute: the connection is gone
    easy.low_speed_limit(1)?;
    easy.low_speed_time(Duration::from_secs(60))?;
    easy.ssl_verify_peer(true)?;
    easy.ssl_verify_host(true)?;
    Ok(easy)
}

fn failure(error: &curl::Error) -> Failure {
    if error.is_peer_failed_verification() || error.is_ssl_cacert() || error.is_ssl_certproblem() {
        Failure::Insecure
    } else if error.is_unsupported_protocol() || error.is_url_malformed() {
        Failure::Link
    } else if error.is_write_error() {
        Failure::Disk(std::io::ErrorKind::Other)
    } else {
        // Name not found, no connection, timeout, cut, TLS handshake...
        Failure::Offline
    }
}

/// Asks a site for a file, or the bytes of `range`, and hands the body to
/// `take` (with the answer's headers). `validator`: the file must not have
/// changed (If-Range). The answer comes back once the body is received,
/// or cut by `take`.
pub fn request(
    link: &str,
    range: Option<Range>,
    validator: &str,
    take: &mut dyn FnMut(&Answer, &[u8]) -> Take,
) -> Result<Answer, Failure> {
    request_within(link, range, validator, take, None)
}

/// The same, each step of it given `most` time at most (a browser waits)
fn request_within(
    link: &str,
    range: Option<Range>,
    validator: &str,
    take: &mut dyn FnMut(&Answer, &[u8]) -> Take,
    most: Option<Duration>,
) -> Result<Answer, Failure> {
    let start_scheme = scheme(link);
    if start_scheme != "http" && start_scheme != "https" {
        return Err(Failure::Link);
    }
    let mut easy = handle().map_err(|error| failure(&error))?;
    if let Some(most) = most {
        easy.timeout(most).map_err(|error| failure(&error))?;
        easy.connect_timeout(most)
            .map_err(|error| failure(&error))?;
    }
    let mut url = link.to_owned();
    for _ in 0..=MOST_REDIRECTS {
        let mut headers = List::new();
        let header = |list: &mut List, line: String| list.append(&line).map_err(|e| failure(&e));
        if let Some(range) = range {
            let to = range.to.map(|to| to.to_string()).unwrap_or_default();
            header(&mut headers, format!("Range: bytes={}-{to}", range.from))?;
            if !validator.is_empty() {
                header(&mut headers, format!("If-Range: {validator}"))?;
            }
        }
        easy.url(&url).map_err(|e| failure(&e))?;
        easy.http_headers(headers).map_err(|e| failure(&e))?;
        let mut answer = Answer {
            url: url.clone(),
            ..Answer::default()
        };
        let mut refused = None;
        let done = {
            let answer = std::cell::RefCell::new(&mut answer);
            let mut transfer = easy.transfer();
            transfer
                .header_function(|line| {
                    answer.borrow_mut().header(line);
                    true
                })
                .map_err(|e| failure(&e))?;
            transfer
                .write_function(|data| {
                    let answer = answer.borrow();
                    // A redirect's or an error's body is not the file
                    if !matches!(answer.code, 200 | 206) {
                        return Ok(data.len());
                    }
                    match take(&answer, data) {
                        Take::More => Ok(data.len()),
                        Take::Enough => {
                            refused = Some(None);
                            Ok(0)
                        }
                        Take::Fail(failure) => {
                            refused = Some(Some(failure));
                            Ok(0)
                        }
                    }
                })
                .map_err(|e| failure(&e))?;
            transfer.perform()
        };
        match (done, refused) {
            (_, Some(Some(failure))) => return Err(failure),
            (_, Some(None)) => {
                answer.cut = true;
                return Ok(answer);
            }
            (Err(error), None) => return Err(failure(&error)),
            (Ok(()), None) => {}
        }
        answer.code = easy.response_code().map_err(|e| failure(&e))?;
        match answer.code {
            200 | 206 => return Ok(answer),
            301 | 302 | 303 | 307 | 308 => {
                let next = easy
                    .redirect_url()
                    .map_err(|e| failure(&e))?
                    .map(str::to_owned)
                    .ok_or(Failure::Other(answer.code))?;
                let next_scheme = scheme(&next);
                if next_scheme != "https" && (next_scheme != "http" || start_scheme == "https") {
                    return Err(Failure::Insecure);
                }
                url = next;
            }
            404 | 410 => return Err(Failure::Missing),
            401 | 403 => return Err(Failure::Denied),
            // The part asked is beyond the file: it changed
            416 => return Err(Failure::Changed),
            408 | 425 | 429 | 500..=599 => return Err(Failure::Busy(answer.code)),
            code => return Err(Failure::Other(code)),
        }
    }
    Err(Failure::TooManyRedirects)
}

/// What a link gives, without receiving it: its first byte only
pub fn probe(link: &str) -> Result<Answer, Failure> {
    probe_within(link, None)
}

/// The same, within `most` for each request (redirects included)
pub fn probe_within(link: &str, most: Option<Duration>) -> Result<Answer, Failure> {
    let mut answer = request_within(
        link,
        Some(Range {
            from: 0,
            to: Some(0),
        }),
        "",
        &mut |answer, _| {
            // A site that ignores the range starts sending the whole file
            if answer.code == 200 {
                Take::Enough
            } else {
                Take::More
            }
        },
        most,
    )?;
    if answer.code == 200 {
        answer.total = answer.length;
    }
    Ok(answer)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn headers_are_read() {
        let mut answer = Answer::default();
        for line in [
            "HTTP/1.1 100 Continue\r\n",
            "HTTP/2 206\r\n",
            "Content-Range: bytes 0-0/4700000000\r\n",
            "content-length: 1\r\n",
            "ETag: \"abc\"\r\n",
            "Last-Modified: Tue, 15 Dec 2026 10:00:00 GMT\r\n",
            "Content-Type: application/x-iso9660-image\r\n",
        ] {
            answer.header(line.as_bytes());
        }
        assert_eq!(answer.code, 206);
        assert_eq!(answer.total, Some(4_700_000_000));
        assert_eq!(answer.from, Some(0));
        assert_eq!(answer.length, Some(1));
        assert_eq!(answer.validator(), "\"abc\"");
        answer.etag = "W/\"weak\"".into();
        assert_eq!(answer.validator(), "Tue, 15 Dec 2026 10:00:00 GMT");
    }

    #[test]
    fn only_web_links() {
        let mut take = |_: &Answer, _: &[u8]| Take::More;
        assert_eq!(
            request("file:///etc/passwd", None, "", &mut take),
            Err(Failure::Link)
        );
        assert_eq!(
            request("ftp://example.org/x", None, "", &mut take),
            Err(Failure::Link)
        );
    }
}

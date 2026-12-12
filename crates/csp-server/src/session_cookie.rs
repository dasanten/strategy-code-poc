//! The session cookie (ADR 0005): its name, reading it from a request's `Cookie` header as
//! `@fastify/cookie` does, and the `Set-Cookie` values that start and end a session.

/// The session cookie's name (`SESSION_COOKIE`) on a server with secure cookies: the live one.
pub const SESSION_COOKIE: &str = "csp_session";

/// The session cookie's name for a server on `port`: [`SESSION_COOKIE`] with secure cookies (the
/// live server, so no Player is logged out by the change), else one of its own per port. A browser
/// keeps cookies per host and ignores the port, so two servers on `localhost` (checkouts side by
/// side, a play test next to a browser flow) would share one cookie: each login would end the
/// other's session for every HTTP request while its socket played on (#1889).
pub fn session_cookie_name(secure_cookies: bool, port: u16) -> String {
    if secure_cookies {
        SESSION_COOKIE.to_owned()
    } else {
        format!("{SESSION_COOKIE}_{port}")
    }
}

/// The `Set-Cookie` value of a new session's cookie `name` (`startSession`).
pub fn start_cookie(name: &str, token: &str, max_age: i64, secure: bool) -> String {
    let secure = if secure { "; Secure" } else { "" };
    format!("{name}={token}; Max-Age={max_age}; Path=/; HttpOnly{secure}; SameSite=Lax")
}

/// The `Set-Cookie` value that clears cookie `name` at logout.
pub fn clear_cookie(name: &str) -> String {
    format!("{name}=; Path=/; Expires=Thu, 01 Jan 1970 00:00:00 GMT")
}

/// The value of percent-encoded `s`, or `s` as sent if it isn't valid percent-encoding (as the
/// `cookie` package's `decode` falls back).
fn percent_decode(s: &str) -> String {
    if !s.contains('%') {
        return s.to_owned();
    }
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            let hex = s.get(i + 1..i + 3).and_then(|h| u8::from_str_radix(h, 16).ok());
            let Some(b) = hex else { return s.to_owned() };
            out.push(b);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8(out).unwrap_or_else(|_| s.to_owned())
}

/// The named cookie in a `Cookie` header, as `@fastify/cookie` parses it: the first one of the
/// name, its value unquoted and percent-decoded.
pub fn cookie_value(header: Option<&str>, name: &str) -> Option<String> {
    for pair in header?.split(';') {
        let Some((key, value)) = pair.split_once('=') else { continue };
        if key.trim() != name {
            continue;
        }
        let value = value.trim();
        let value = value.strip_prefix('"').and_then(|v| v.strip_suffix('"')).unwrap_or(value);
        return Some(percent_decode(value));
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_session_cookie_as_fastify_cookie_does() {
        assert_eq!(
            cookie_value(Some("a=1; csp_session=abc"), "csp_session").as_deref(),
            Some("abc")
        );
        assert_eq!(cookie_value(Some("csp_session=a%2Bb"), "csp_session").as_deref(), Some("a+b"));
        // Not valid percent-encoding: kept as sent, so it matches no session (#512).
        assert_eq!(
            cookie_value(Some("csp_session=%E0%A4%A"), "csp_session").as_deref(),
            Some("%E0%A4%A")
        );
        assert_eq!(cookie_value(Some("other=1"), "csp_session"), None);
        assert_eq!(cookie_value(None, "csp_session"), None);
    }

    #[test]
    fn names_the_cookie_per_port_without_secure_cookies_and_as_ever_with_them() {
        assert_eq!(session_cookie_name(true, 8080), SESSION_COOKIE);
        assert_eq!(session_cookie_name(false, 3188), "csp_session_3188");
        assert_ne!(session_cookie_name(false, 3188), session_cookie_name(false, 3189));
    }
}

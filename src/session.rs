use crate::ZeError;
use std::{fmt, mem};
use zeroize::Zeroizing;

// Estes tipos podem aparecer em estruturas que derivam Debug.
macro_rules! masked_debug {
    ($($name:ident),+) => {$(
        impl fmt::Debug for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str(concat!(stringify!($name), "(***)"))
            }
        }
    )+};
}

#[derive(Clone)]
pub struct Email(pub(crate) Zeroizing<String>);

impl Email {
    pub fn new(value: impl Into<String>) -> Result<Self, ZeError> {
        let value = Zeroizing::new(value.into());
        let valid = value.split_once('@').is_some_and(|(local, domain)| {
            !local.is_empty() && !domain.is_empty() && !domain.contains('@')
        });
        if !valid || value.chars().any(|c| c.is_whitespace() || c.is_control()) {
            return Err(ZeError::InvalidInput { field: "email" });
        }
        Ok(Self(value))
    }

    pub fn into_inner(mut self) -> String {
        mem::take(&mut *self.0)
    }
}

pub struct MfaCode(pub(crate) Zeroizing<String>);

impl MfaCode {
    pub fn new(value: impl Into<String>) -> Result<Self, ZeError> {
        let value = Zeroizing::new(value.into());
        if value.len() != 6 || !value.bytes().all(|c| c.is_ascii_digit()) {
            return Err(ZeError::InvalidInput { field: "code" });
        }
        Ok(Self(value))
    }
}

pub struct LoginChallenge {
    pub(crate) session_token: Zeroizing<String>,
    pub(crate) username: Email,
}

impl LoginChallenge {
    pub fn from_parts(session_token: String, username: Email) -> Result<Self, ZeError> {
        let session_token = Zeroizing::new(session_token);
        if session_token.trim().is_empty() {
            return Err(ZeError::InvalidInput {
                field: "session_token",
            });
        }
        Ok(Self {
            session_token,
            username,
        })
    }

    pub fn into_parts(mut self) -> (String, Email) {
        (mem::take(&mut *self.session_token), self.username)
    }
}

pub struct Session {
    access_token: Zeroizing<String>,
    refresh_token: Zeroizing<String>,
}

impl Session {
    pub(crate) fn cookie(&self) -> Result<reqwest::header::HeaderValue, ZeError> {
        for token in [&self.access_token, &self.refresh_token] {
            if !token
                .bytes()
                .all(|b| matches!(b, 0x21 | 0x23..=0x2B | 0x2D..=0x3A | 0x3C..=0x5B | 0x5D..=0x7E))
            {
                return Err(ZeError::InvalidInput { field: "tokens" });
            }
        }
        let text = Zeroizing::new(format!(
            "seu_ze_access_token={}; seu_ze_refresh_token={}",
            self.access_token.as_str(),
            self.refresh_token.as_str()
        ));
        let mut header = reqwest::header::HeaderValue::from_bytes(text.as_bytes())
            .map_err(|_| ZeError::InvalidInput { field: "tokens" })?;
        header.set_sensitive(true);
        Ok(header)
    }

    pub fn from_parts(access_token: String, refresh_token: String) -> Result<Self, ZeError> {
        let access_token = Zeroizing::new(access_token);
        let refresh_token = Zeroizing::new(refresh_token);
        if access_token.trim().is_empty() || refresh_token.trim().is_empty() {
            return Err(ZeError::InvalidInput { field: "tokens" });
        }
        Ok(Self {
            access_token,
            refresh_token,
        })
    }

    pub fn into_parts(mut self) -> (String, String) {
        (
            mem::take(&mut *self.access_token),
            mem::take(&mut *self.refresh_token),
        )
    }
}

masked_debug!(Email, MfaCode, LoginChallenge, Session);

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn marks_cookie_sensitive() {
        let session =
            Session::from_parts("access-fixture".into(), "refresh-fixture".into()).unwrap();
        assert!(session.cookie().unwrap().is_sensitive());
    }
}

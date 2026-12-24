use crate::{Email, LoginChallenge, MfaCode, Session, ZeApiError, ZeClient, ZeError};
use serde_json::{Value, json};

const LOGIN: &str = "mutation sellerLogin($username: String!, $password: String!) {
  login(username: $username, password: $password) { accessToken refreshToken username }
}";
const CONFIRM: &str =
    "mutation sellerConfirmLogin($sessionToken: String!, $code: String!, $username: String!) {
  confirmLoginCode(sessionToken: $sessionToken, code: $code, username: $username) {
    accessToken refreshToken username isPhoneNumberVerified
  }
}";

pub struct Auth<'a>(pub(crate) &'a ZeClient);

#[derive(Debug)]
pub enum LoginOutcome {
    MfaRequired(LoginChallenge),
    Authenticated(Session),
}

impl Auth<'_> {
    pub async fn login(&self, email: &Email, password: &str) -> Result<LoginOutcome, ZeError> {
        let data = self
            .0
            .request(
                "sellerLogin",
                LOGIN,
                json!({"username":email.0.as_str(),"password":password}),
                ZeError::LoginRejected,
            )
            .await?;
        if let Some(token) = data
            .pointer("/error/details/session_token")
            .and_then(Value::as_str)
            .filter(|t| !t.trim().is_empty())
        {
            return Ok(LoginOutcome::MfaRequired(LoginChallenge::from_parts(
                token.to_owned(),
                email.clone(),
            )?));
        }
        if let Some(error) = api_error(&data, "sellerLogin")? {
            return Err(error.classify(ZeError::LoginRejected));
        }
        session(&data["login"], "sellerLogin").map(LoginOutcome::Authenticated)
    }

    pub async fn confirm_code(
        &self,
        challenge: &LoginChallenge,
        code: &MfaCode,
    ) -> Result<Session, ZeError> {
        let data = self.0.request("sellerConfirmLogin", CONFIRM, json!({"username":challenge.username.0.as_str(),"sessionToken":challenge.session_token.as_str(),"code":code.0.as_str()}), ZeError::CodeRejected).await?;
        if let Some(error) = api_error(&data, "sellerConfirmLogin")? {
            return Err(error.classify(ZeError::CodeRejected));
        }
        session(&data["confirmLoginCode"], "sellerConfirmLogin")
    }
}

fn api_error(data: &Value, operation: &'static str) -> Result<Option<ZeApiError>, ZeError> {
    match &data["error"] {
        Value::Null => Ok(None),
        value @ Value::Object(_) => Ok(Some(ZeApiError::parse(value))),
        _ => Err(ZeError::UnexpectedResponse { operation }),
    }
}

fn session(value: &Value, operation: &'static str) -> Result<Session, ZeError> {
    let token = |key: &str| {
        value[key]
            .as_str()
            .map(str::to_owned)
            .ok_or(ZeError::UnexpectedResponse { operation })
    };
    Session::from_parts(token("accessToken")?, token("refreshToken")?)
        .map_err(|_| ZeError::UnexpectedResponse { operation })
}

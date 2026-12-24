use crate::{Auth, Orders, Session, Shop, ZeApiError, ZeError};
use reqwest::{Client, Url, header, redirect, retry};
use serde_json::{Value, json};
use std::{net::IpAddr, time::Duration};

pub struct ZeClient {
    http: Client,
    endpoint: Url,
}

impl ZeClient {
    pub fn new() -> Result<Self, ZeError> {
        Self::with_endpoint("https://seller-api.ze.delivery/graphql")
    }

    /// Endereço GraphQL completo. HTTP em texto claro é aceito apenas em loopback.
    pub fn with_endpoint(endpoint: &str) -> Result<Self, ZeError> {
        let endpoint = Url::parse(endpoint).map_err(|_| ZeError::Configuration)?;
        let local = endpoint.host_str().is_some_and(|host| {
            host == "localhost"
                || host
                    .trim_matches(['[', ']'])
                    .parse::<IpAddr>()
                    .is_ok_and(|ip| ip.is_loopback())
        });
        if !(endpoint.scheme() == "https" || endpoint.scheme() == "http" && local)
            || !endpoint.username().is_empty()
            || endpoint.password().is_some()
        {
            return Err(ZeError::Configuration);
        }
        let builder = Client::builder();
        let builder = if local { builder.no_proxy() } else { builder };
        let http = builder
            .redirect(redirect::Policy::none())
            .retry(retry::never())
            .timeout(Duration::from_secs(20))
            .build()
            .map_err(|_| ZeError::Configuration)?;
        Ok(Self { http, endpoint })
    }

    pub fn auth(&self) -> Auth<'_> {
        Auth(self)
    }

    pub(crate) async fn request(
        &self,
        operation: &'static str,
        query: &str,
        variables: Value,
        reject: fn(ZeApiError) -> ZeError,
    ) -> Result<Value, ZeError> {
        self.send(operation, query, variables, None, Some(reject))
            .await
    }

    pub fn shop(&self) -> Shop<'_> {
        Shop(self)
    }
    pub fn orders(&self) -> Orders<'_> {
        Orders(self)
    }

    pub(crate) async fn query(
        &self,
        operation: &'static str,
        query: &str,
        variables: Value,
        session: &Session,
    ) -> Result<Value, ZeError> {
        self.send(operation, query, variables, Some(session), None)
            .await
    }

    async fn send(
        &self,
        operation: &'static str,
        query: &str,
        variables: Value,
        session: Option<&Session>,
        reject: Option<fn(ZeApiError) -> ZeError>,
    ) -> Result<Value, ZeError> {
        let request = self
            .http
            .post(self.endpoint.clone())
            .header(header::ORIGIN, "https://seu.ze.delivery")
            .header(header::REFERER, "https://seu.ze.delivery")
            .json(&json!({"operationName":operation, "query":query, "variables":variables}));
        let request = if let Some(session) = session {
            request.header(header::COOKIE, session.cookie()?)
        } else {
            request
        };
        let response = request.send().await?;
        let status = response.status().as_u16();
        match status {
            401 if session.is_some() => return Err(ZeError::SessionExpired),
            400 if session.is_some() => (),
            401 | 403 => (),
            429 | 500..=599 => return Err(ZeError::Unavailable { status }),
            200..=299 => (),
            _ => return Err(ZeError::UnexpectedResponse { operation }),
        }
        let denied = matches!(status, 400 | 401 | 403);
        let unexpected = || {
            if denied {
                ZeError::HttpStatus { status }
            } else {
                ZeError::UnexpectedResponse { operation }
            }
        };
        let bytes = response.bytes().await?;
        let mut envelope: Value = serde_json::from_slice(&bytes).map_err(|_| unexpected())?;
        if !envelope["errors"].is_null() {
            let errors = envelope["errors"].as_array().ok_or_else(unexpected)?;
            if !errors.is_empty() {
                let errors: Vec<_> = errors.iter().map(ZeApiError::parse).collect();
                if denied && session.is_some() && !errors.iter().any(recognizable_error) {
                    return Err(unexpected());
                }
                if session.is_some()
                    && errors
                        .iter()
                        .any(|error| authentication_error(error, status))
                {
                    return Err(ZeError::SessionExpired);
                }
                return Err(ZeError::Api(errors));
            }
        }
        if denied || (session.is_some() && !envelope["data"]["error"].is_null()) {
            let error = ZeApiError::parse(&envelope["data"]["error"]);
            if !recognizable_error(&error) {
                return Err(unexpected());
            }
            return Err(match reject {
                Some(reject) => error.classify(reject),
                None if authentication_error(&error, status) => ZeError::SessionExpired,
                None => ZeError::Api(vec![error]),
            });
        }
        if !envelope["data"].is_object() {
            return Err(unexpected());
        }
        Ok(envelope["data"].take())
    }
}

fn recognizable_error(error: &ZeApiError) -> bool {
    error.code.is_some()
        || error.kind.is_some()
        || error.title.is_some()
        || !error.messages.is_empty()
}

fn authentication_error(error: &ZeApiError, status: u16) -> bool {
    let matches_code = |value: &str| {
        matches!(
            value.to_ascii_uppercase().as_str(),
            "UNAUTHENTICATED"
                | "UNAUTHORIZED"
                | "INVALID_TOKEN"
                | "TOKEN_EXPIRED"
                | "SESSION_EXPIRED"
        )
    };
    if let Some(code) = error.code.as_deref().or(error.kind.as_deref()) {
        return matches_code(code);
    }
    status != 400
        && error.title.iter().chain(&error.messages).any(|text| {
            let text = text.to_ascii_lowercase();
            [
                "unauthenticated",
                "unauthorized",
                "token expired",
                "invalid token",
                "session expired",
                "not authorized",
            ]
            .iter()
            .any(|pattern| text.contains(pattern))
        })
}

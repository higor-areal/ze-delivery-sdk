use serde_json::Value;
use std::fmt;
use thiserror::Error;

#[derive(Debug, PartialEq, Eq)]
pub enum NetworkKind {
    Connect,
    Timeout,
    Transport,
}

#[derive(Default)]
pub struct ZeApiError {
    pub code: Option<String>,
    pub kind: Option<String>,
    pub title: Option<String>,
    pub messages: Vec<String>,
}

impl ZeApiError {
    pub(crate) fn classify(self, reject: fn(Self) -> ZeError) -> ZeError {
        if self.code.as_deref() == Some("GQL_0001") {
            ZeError::Api(vec![self])
        } else {
            reject(self)
        }
    }
    pub(crate) fn parse(value: &Value) -> Self {
        let string = |key: &str| value[key].as_str().map(str::to_owned);
        let messages = match &value["messages"] {
            Value::Array(items) => items
                .iter()
                .filter_map(Value::as_str)
                .map(str::to_owned)
                .collect(),
            Value::String(message) => vec![message.clone()],
            _ => string("message").into_iter().collect(),
        };
        Self {
            code: string("code").or_else(|| {
                value
                    .pointer("/extensions/code")?
                    .as_str()
                    .map(str::to_owned)
            }),
            kind: string("type"),
            title: string("title"),
            messages,
        }
    }
}

impl fmt::Debug for ZeApiError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("ZeApiError(***)")
    }
}

#[derive(Debug, Error)]
pub enum ZeError {
    #[error("Entrada inválida ({field})")]
    InvalidInput { field: &'static str },
    #[error("Falha na configuração HTTP")]
    Configuration,
    #[error("Falha de rede ({kind:?})")]
    Network { kind: NetworkKind },
    #[error("Serviço indisponível (HTTP {status})")]
    Unavailable { status: u16 },
    #[error("Resposta HTTP {status}")]
    HttpStatus { status: u16 },
    #[error("Sessão expirada")]
    SessionExpired,
    #[error("Login recusado")]
    LoginRejected(ZeApiError),
    #[error("Código recusado")]
    CodeRejected(ZeApiError),
    #[error("Erro da API")]
    Api(Vec<ZeApiError>),
    #[error("Resposta inesperada em {operation}")]
    UnexpectedResponse { operation: &'static str },
}

impl From<reqwest::Error> for ZeError {
    fn from(e: reqwest::Error) -> Self {
        let kind = if e.is_timeout() {
            NetworkKind::Timeout
        } else if e.is_connect() {
            NetworkKind::Connect
        } else {
            NetworkKind::Transport
        };
        Self::Network { kind }
    }
}

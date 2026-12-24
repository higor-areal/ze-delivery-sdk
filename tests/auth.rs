use serde_json::{Value, json};
use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader},
    net::{TcpListener, TcpStream},
    task::JoinHandle,
};
use ze_delivery_sdk::{Email, LoginChallenge, LoginOutcome, MfaCode, Session, ZeClient, ZeError};

const USER: &str = "parceiro@example.invalid";
const PASSWORD: &str = "senha-ficticia";

fn email() -> Email {
    Email::new(USER).unwrap()
}

async fn read_request(socket: &mut TcpStream) -> Value {
    let mut reader = BufReader::new(socket);
    let mut headers = String::new();
    loop {
        let n = reader.read_line(&mut headers).await.unwrap();
        assert!(n > 0, "Cabeçalhos incompletos");
        if headers.ends_with("\r\n\r\n") {
            break;
        }
    }
    let headers = headers.to_ascii_lowercase();
    assert!(headers.starts_with("post /graphql http/1.1\r\n"));
    for required in [
        "content-type: application/json",
        "origin: https://seu.ze.delivery",
        "referer: https://seu.ze.delivery",
    ] {
        assert!(headers.lines().any(|line| line == required));
    }
    assert!(!headers.lines().any(|line| line.starts_with("cookie:")));
    let length = headers
        .lines()
        .find_map(|line| line.strip_prefix("content-length: "))
        .unwrap()
        .parse()
        .unwrap();
    let mut body = vec![0; length];
    reader.read_exact(&mut body).await.unwrap();
    serde_json::from_slice(&body).unwrap()
}

async fn server(responses: Vec<(u16, Value)>) -> (ZeClient, JoinHandle<Vec<Value>>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let endpoint = format!("http://{}/graphql", listener.local_addr().unwrap());
    let client = ZeClient::with_endpoint(&endpoint).unwrap();
    let handle = tokio::spawn(async move {
        let mut requests = Vec::new();
        for (status, body) in responses {
            let (mut socket, _) = listener.accept().await.unwrap();
            requests.push(read_request(&mut socket).await);
            let body = body
                .as_str()
                .map(str::to_owned)
                .unwrap_or_else(|| body.to_string());
            let headers = format!(
                "HTTP/1.1 {status} Fixture\r\nContent-Type: application/json\r\nContent-Length: {}\r\nSet-Cookie: fixture=test\r\nLocation: {endpoint}\r\nConnection: close\r\n\r\n",
                body.len()
            );
            socket.write_all(headers.as_bytes()).await.unwrap();
            socket.write_all(body.as_bytes()).await.unwrap();
        }
        requests
    });
    (client, handle)
}

#[tokio::test]
async fn requests_and_confirms_email_code() {
    let (client, captured) = server(vec![
        (200, json!({"data":{"error":{"details":{"session_token":"temporario"}}}})),
        (200, json!({"data":{"confirmLoginCode":{"accessToken":"acesso","refreshToken":"renovacao"}}})),
    ]).await;
    let outcome = client.auth().login(&email(), PASSWORD).await.unwrap();
    let LoginOutcome::MfaRequired(challenge) = outcome else {
        panic!("Esperava desafio por e-mail")
    };
    let (token, user) = challenge.into_parts();
    assert_eq!(token, "temporario");
    assert_eq!(user.clone().into_inner(), USER);
    let challenge = LoginChallenge::from_parts(token, user).unwrap();
    let code = MfaCode::new("012345").unwrap();
    let session = client.auth().confirm_code(&challenge, &code).await.unwrap();
    let (access, refresh) = session.into_parts();
    assert_eq!(
        Session::from_parts(access, refresh).unwrap().into_parts(),
        ("acesso".into(), "renovacao".into())
    );
    let requests = captured.await.unwrap();
    assert_eq!(requests[0]["operationName"], "sellerLogin");
    assert_eq!(
        requests[0]["variables"],
        json!({"username":USER,"password":PASSWORD})
    );
    assert!(
        requests[0]["query"]
            .as_str()
            .unwrap()
            .contains("login(username: $username, password: $password)")
    );
    assert_eq!(requests[1]["operationName"], "sellerConfirmLogin");
    assert_eq!(
        requests[1]["variables"],
        json!({"username":USER,"sessionToken":"temporario","code":"012345"})
    );
    assert!(requests[1]["query"].as_str().unwrap().contains(
        "confirmLoginCode(sessionToken: $sessionToken, code: $code, username: $username)"
    ));
}

#[tokio::test]
async fn accepts_direct_login() {
    let (client, captured) = server(vec![(
        200,
        json!({"data":{"login":{"accessToken":"a","refreshToken":"b"}}}),
    )])
    .await;
    let LoginOutcome::Authenticated(session) =
        client.auth().login(&email(), PASSWORD).await.unwrap()
    else {
        panic!("Esperava sessão")
    };
    assert_eq!(session.into_parts(), ("a".into(), "b".into()));
    captured.await.unwrap();
}

#[tokio::test]
async fn distinguishes_wrong_password_and_wrong_code() {
    let error = json!({"data":{"error":{"code":"FIXTURE","type":USER,"title":PASSWORD,"messages":["012345"]}}});
    let (client, captured) = server(vec![(200, error.clone()), (200, error)]).await;
    let login = client.auth().login(&email(), PASSWORD).await.unwrap_err();
    let challenge = LoginChallenge::from_parts("temporario".into(), email()).unwrap();
    let code = client
        .auth()
        .confirm_code(&challenge, &MfaCode::new("012345").unwrap())
        .await
        .unwrap_err();
    for err in [&login, &code] {
        let rendered = format!("{err:?} {err}");
        for secret in [USER, PASSWORD, "012345", "FIXTURE"] {
            assert!(!rendered.contains(secret));
        }
    }
    assert!(
        matches!(login,ZeError::LoginRejected(ref api) if api.code.as_deref()==Some("FIXTURE"))
    );
    assert!(matches!(code, ZeError::CodeRejected(_)));
    captured.await.unwrap();
}

#[tokio::test]
async fn reports_transport_failure() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let client = ZeClient::with_endpoint(&format!(
        "http://{}/graphql",
        listener.local_addr().unwrap()
    ))
    .unwrap();
    let close = tokio::spawn(async move {
        let (mut socket, _) = listener.accept().await.unwrap();
        read_request(&mut socket).await;
    });
    assert!(matches!(
        client.auth().login(&email(), PASSWORD).await,
        Err(ZeError::Network { .. })
    ));
    close.await.unwrap();
}

#[tokio::test]
async fn classifies_status_envelope_and_missing_tokens() {
    for (status, body) in [
        (302, json!(null)),
        (401, json!({"data":{"error":{"code":"FIXTURE"}}})),
        (429, json!(null)),
        (503, json!(null)),
        (
            200,
            json!({"errors":[{"message":USER}],"data":{"login":{"accessToken":"a","refreshToken":"b"}}}),
        ),
        (200, json!({})),
        (200, json!({"data":{"login":{"accessToken":"a"}}})),
    ] {
        let (client, captured) = server(vec![(status, body.clone())]).await;
        let error = client.auth().login(&email(), PASSWORD).await.unwrap_err();
        match status {
            401 => assert!(matches!(error, ZeError::LoginRejected(_))),
            429 | 503 => assert!(matches!(error,ZeError::Unavailable { status: s } if s==status)),
            200 if body["errors"].is_array() => assert!(matches!(error, ZeError::Api(_))),
            _ => assert!(matches!(
                error,
                ZeError::UnexpectedResponse {
                    operation: "sellerLogin"
                }
            )),
        }
        captured.await.unwrap();
    }
}

#[test]
fn validates_inputs_and_masks_secret_types() {
    assert!(Email::new("invalido").is_err());
    for value in ["12345", "1234567", "abcdef", "１２３４５６"] {
        assert!(MfaCode::new(value).is_err());
    }
    assert!(Session::from_parts("".into(), "b".into()).is_err());
    assert!(LoginChallenge::from_parts(" ".into(), email()).is_err());
    let code = MfaCode::new("012345").unwrap();
    let session = LoginOutcome::Authenticated(
        Session::from_parts("acesso".into(), "renovacao".into()).unwrap(),
    );
    let challenge = LoginOutcome::MfaRequired(
        LoginChallenge::from_parts("temporario".into(), email()).unwrap(),
    );
    let rendered = format!("{:?} {code:?} {session:?} {challenge:?}", email());
    for secret in [USER, "012345", "acesso", "renovacao", "temporario"] {
        assert!(!rendered.contains(secret));
    }
}

/// regressão: página de bloqueio mantém o status e não acusa senha incorreta.
#[tokio::test]
async fn regression_block_page() {
    let (client, _) = server(vec![(403, json!("<html>blocked</html>"))]).await;
    let err = client.auth().login(&email(), PASSWORD).await.unwrap_err();
    assert!(err.to_string().contains("403"), "{err:?}");
}

/// regressão: erro de schema é da API nos dois passos.
#[tokio::test]
async fn regression_schema() {
    for confirm in [false, true] {
        let (client, _) = server(vec![(200, json!({"data":{"error":{"code":"GQL_0001"}}}))]).await;
        let err = if confirm {
            confirmation(&client).await.unwrap_err()
        } else {
            client.auth().login(&email(), PASSWORD).await.unwrap_err()
        };
        assert!(
            matches!(err,ZeError::Api(ref errors) if errors[0].code.as_deref()==Some("GQL_0001")),
            "{err:?}"
        );
    }
}

async fn confirmation(client: &ZeClient) -> Result<Session, ZeError> {
    let challenge = LoginChallenge::from_parts("temporario".into(), email()).unwrap();
    client
        .auth()
        .confirm_code(&challenge, &MfaCode::new("012345").unwrap())
        .await
}

/// regressão: o endpoint local continua acessível com proxy HTTP configurado.
#[test]
fn regression_local_proxy() {
    let result = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "accepts_direct_login"])
        .env("http_proxy", "http://127.0.0.1:1")
        .env("HTTP_PROXY", "http://127.0.0.1:1")
        .env("no_proxy", "")
        .env("NO_PROXY", "")
        .status()
        .unwrap();
    assert!(result.success());
}

#[tokio::test]
async fn confirmation_errors() {
    for status in [401, 403] {
        let (client, _) = server(vec![
            (status, json!({"data":{"error":{"code":"FIXTURE"}}})),
            (status, json!("<html/>")),
        ])
        .await;
        assert!(
            matches!(confirmation(&client).await,Err(ZeError::CodeRejected(error)) if error.code.as_deref()==Some("FIXTURE"))
        );
        assert!(
            matches!(confirmation(&client).await,Err(ZeError::HttpStatus {status:s}) if s==status)
        );
    }
    for body in [json!("<html/>"), json!({"data":{"confirmLoginCode":{}}})] {
        let (client, _) = server(vec![(200, body)]).await;
        assert!(matches!(
            confirmation(&client).await,
            Err(ZeError::UnexpectedResponse {
                operation: "sellerConfirmLogin"
            })
        ));
    }
}

#[test]
fn rejects_remote_plaintext() {
    assert!(matches!(
        ZeClient::with_endpoint("http://example.invalid/graphql"),
        Err(ZeError::Configuration)
    ));
}

#[tokio::test]
async fn classifies_connection_and_timeout() {
    use ze_delivery_sdk::NetworkKind;
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let client = ZeClient::with_endpoint(&format!(
        "http://{}/graphql",
        listener.local_addr().unwrap()
    ))
    .unwrap();
    assert!(matches!(
        confirmation(&client).await,
        Err(ZeError::Network {
            kind: NetworkKind::Timeout
        })
    ));
    drop(listener);
    assert!(matches!(
        confirmation(&client).await,
        Err(ZeError::Network {
            kind: NetworkKind::Connect
        })
    ));
}

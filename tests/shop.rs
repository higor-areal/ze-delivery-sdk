use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use ze_delivery_sdk::{Session, ZeClient, ZeError};

#[tokio::test]
async fn reads_shop_and_isolates_sessions() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let client = ZeClient::with_endpoint(&format!(
        "http://{}/graphql",
        listener.local_addr().unwrap()
    ))
    .unwrap();
    let handle = std::thread::spawn(move || {
        for (index, (status, body)) in [
            (
                200,
                r#"{"data":{"seller":{"shop":{"isOpen":true,"isTimeInsideWorking":false}}}}"#,
            ),
            (
                200,
                r#"{"data":{"seller":{"shop":{"isOpen":false,"isTimeInsideWorking":true}}}}"#,
            ),
            (401, ""),
            (403, "<html/>"),
            (200, r#"{"data":{"seller":{}}}"#),
            (
                200,
                r#"{"errors":[{"extensions":{"code":"UNAUTHENTICATED"}}]}"#,
            ),
            (403, r#"{"data":{"error":{"code":"SESSION_EXPIRED"}}}"#),
        ]
        .into_iter()
        .enumerate()
        {
            let (mut stream, _) = listener.accept().unwrap();
            let mut reader = BufReader::new(&stream);
            let mut length = None;
            let mut cookies = Vec::new();
            for line in reader.by_ref().lines() {
                let line = line.unwrap();
                if line.is_empty() {
                    break;
                }
                if let Some((key, value)) = line.split_once(": ") {
                    if key.eq_ignore_ascii_case("content-length") {
                        length = Some(value.parse().unwrap());
                    }
                    if key.eq_ignore_ascii_case("cookie") {
                        cookies.push(value.to_owned());
                    }
                }
            }
            assert_eq!(
                cookies,
                [format!(
                    "seu_ze_access_token=a{index}; seu_ze_refresh_token=r{index}"
                )]
            );
            let mut body_bytes = vec![0; length.unwrap()];
            reader.read_exact(&mut body_bytes).unwrap();
            let request: Value = serde_json::from_slice(&body_bytes).unwrap();
            assert_eq!(request["operationName"], "sellerStatus");
            assert_eq!(request["variables"], json!({}));
            write!(stream,"HTTP/1.1 {status} Fixture\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",body.len()).unwrap();
        }
    });
    for index in 0..7 {
        let session = Session::from_parts(format!("a{index}"), format!("r{index}")).unwrap();
        let result = client.shop().status(&session).await;
        match index {
            0 | 1 => {
                let shop = result.unwrap();
                assert_eq!(shop.is_open, Some(index == 0));
                assert_eq!(shop.is_time_inside_working, Some(index == 1));
            }
            2 | 5 | 6 => assert!(matches!(result, Err(ZeError::SessionExpired))),
            3 => assert!(matches!(result, Err(ZeError::HttpStatus { status: 403 }))),
            _ => assert!(matches!(result, Err(ZeError::UnexpectedResponse { .. }))),
        }
    }
    handle.join().unwrap();
    let bad = Session::from_parts("a; extra=x".into(), "r".into()).unwrap();
    assert!(matches!(
        client.shop().status(&bad).await,
        Err(ZeError::InvalidInput { .. })
    ));
}

#[tokio::test]
async fn login_authentication_error_is_not_an_expired_session() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let client = ZeClient::with_endpoint(&format!(
        "http://{}/graphql",
        listener.local_addr().unwrap()
    ))
    .unwrap();
    let server = std::thread::spawn(move || {
        let (mut socket, _) = listener.accept().unwrap();
        let mut reader = BufReader::new(&socket);
        let mut size = 0;
        for line in reader.by_ref().lines() {
            let line = line.unwrap();
            if line.is_empty() {
                break;
            }
            if let Some(v) = line.to_ascii_lowercase().strip_prefix("content-length: ") {
                size = v.parse().unwrap();
            }
        }
        reader.read_exact(&mut vec![0; size]).unwrap();
        let body = r#"{"errors":[{"extensions":{"code":"UNAUTHENTICATED"}}]}"#;
        write!(
            socket,
            "HTTP/1.1 401 Unauthorized\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        )
        .unwrap();
    });
    let email = ze_delivery_sdk::Email::new("fixture@example.invalid").unwrap();
    assert!(matches!(
        client.auth().login(&email, "fixture").await,
        Err(ZeError::Api(_))
    ));
    server.join().unwrap();
}

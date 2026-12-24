use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use ze_delivery_sdk::{PickupCode, PickupOutcome, Session, ZeClient, ZeError, orders::OrderNumber};

fn session() -> Session {
    Session::from_parts("a".into(), "r".into()).unwrap()
}

async fn confirm(status: u16, body: Value) -> Result<PickupOutcome, ZeError> {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let client = ZeClient::with_endpoint(&format!(
        "http://{}/graphql",
        listener.local_addr().unwrap()
    ))
    .unwrap();
    let remaining = listener.try_clone().unwrap();
    let server = std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let mut reader = BufReader::new(&stream);
        let mut headers = String::new();
        while !headers.ends_with("\r\n\r\n") {
            assert!(reader.read_line(&mut headers).unwrap() > 0);
        }
        let headers = headers.to_ascii_lowercase();
        assert!(
            headers
                .lines()
                .any(|line| line == "cookie: seu_ze_access_token=a; seu_ze_refresh_token=r")
        );
        let size = headers
            .lines()
            .find_map(|line| line.strip_prefix("content-length: "))
            .unwrap()
            .parse()
            .unwrap();
        let mut bytes = vec![0; size];
        reader.read_exact(&mut bytes).unwrap();
        let request: Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(request["operationName"], "RegisterDeliveryWithCode");
        assert_eq!(
            request["variables"],
            json!({"orderNumber":"001","deliveryCode":"0034"})
        );
        let query = request["query"]
            .as_str()
            .unwrap()
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        assert_eq!(
            query,
            "mutation RegisterDeliveryWithCode($orderNumber: String!, $deliveryCode: String!) { registerDeliveryWithCode(orderNumber: $orderNumber, deliveryCode: $deliveryCode) { ok attempt attemptLimit messages { category target key args } } }"
        );
        let body = body.to_string();
        write!(
            stream,
            "HTTP/1.1 {status} Fixture\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        )
        .unwrap();
    });
    let result = client
        .orders()
        .confirm_pickup(
            &session(),
            &OrderNumber::try_from("001".to_owned()).unwrap(),
            &PickupCode::new("0034").unwrap(),
        )
        .await;
    server.join().unwrap();
    remaining.set_nonblocking(true).unwrap();
    assert_eq!(
        remaining.accept().unwrap_err().kind(),
        std::io::ErrorKind::WouldBlock,
        "chamada duplicada"
    );
    result
}

#[tokio::test]
async fn confirms_only_on_true() {
    let body =
        json!({"data":{"registerDeliveryWithCode":{"ok":true,"attempt":"1","attemptLimit":-1}}});
    let PickupOutcome::Confirmed(details) = confirm(200, body).await.unwrap() else {
        panic!("esperada confirmação")
    };
    assert!(details.attempt.is_none() && details.attempt_limit.is_none());
}

#[tokio::test]
async fn preserves_refusal_details() {
    let body = json!({"data":{"registerDeliveryWithCode":{"ok":false,"attempt":1,"attemptLimit":3,"messages":[{"category":"VALIDATION","target":"order","key":"invalid_order_status_for_pickup_validation","args":["9"]}]}}});
    let PickupOutcome::Refused(details) = confirm(200, body).await.unwrap() else {
        panic!("esperada recusa")
    };
    assert_eq!((details.attempt, details.attempt_limit), (Some(1), Some(3)));
    let [message] = details.messages.as_slice() else {
        panic!("esperada uma mensagem")
    };
    assert_eq!(message.category.as_deref(), Some("VALIDATION"));
    assert_eq!(
        message.key.as_deref(),
        Some("invalid_order_status_for_pickup_validation")
    );
}

#[tokio::test]
async fn rejects_ambiguous_results() {
    for result in [json!({}), json!({"ok":"true"}), json!(null)] {
        assert!(matches!(
            confirm(200, json!({"data":{"registerDeliveryWithCode":result}})).await,
            Err(ZeError::UnexpectedResponse {
                operation: "RegisterDeliveryWithCode"
            })
        ));
    }
}

#[tokio::test]
async fn reports_expiry_and_server_failure_without_retry() {
    assert!(matches!(
        confirm(401, json!({})).await,
        Err(ZeError::SessionExpired)
    ));
    assert!(matches!(
        confirm(500, json!({})).await,
        Err(ZeError::Unavailable { status: 500 })
    ));
}

#[tokio::test]
async fn errors_override_ok_true() {
    let body = json!({"data":{"registerDeliveryWithCode":{"ok":true}},"errors":[{"extensions":{"code":"FIXTURE"}}]});
    assert!(matches!(confirm(200, body).await, Err(ZeError::Api(_))));
}

/// Lê uma requisição inteira, com cabeçalhos e corpo.
fn read_request(reader: &mut BufReader<&std::net::TcpStream>) {
    let mut size = 0;
    loop {
        let mut line = String::new();
        assert!(reader.read_line(&mut line).unwrap() > 0);
        if let Some(value) = line.to_ascii_lowercase().strip_prefix("content-length: ") {
            size = value.trim().parse().unwrap();
        }
        if line == "\r\n" {
            break;
        }
    }
    reader.read_exact(&mut vec![0; size]).unwrap();
}

#[tokio::test]
async fn does_not_resend_when_connection_drops() {
    for reused in [false, true] {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let client = ZeClient::with_endpoint(&format!(
            "http://{}/graphql",
            listener.local_addr().unwrap()
        ))
        .unwrap();
        let remaining = listener.try_clone().unwrap();
        let server = std::thread::spawn(move || {
            let (stream, _) = listener.accept().unwrap();
            let mut reader = BufReader::new(&stream);
            if reused {
                read_request(&mut reader);
                let body = r#"{"data":{"registerDeliveryWithCode":{"ok":false}}}"#;
                write!(
                    &stream,
                    "HTTP/1.1 200 Fixture\r\nContent-Length: {}\r\n\r\n{body}",
                    body.len()
                )
                .unwrap();
            }
            // Recebe a mutação e fecha sem responder.
            read_request(&mut reader);
        });
        let session = session();
        let number = OrderNumber::try_from("001".to_owned()).unwrap();
        let code = PickupCode::new("0034").unwrap();
        let orders = client.orders();
        if reused {
            let first = orders.confirm_pickup(&session, &number, &code).await;
            assert!(matches!(first, Ok(PickupOutcome::Refused(_))));
        }
        let result = orders.confirm_pickup(&session, &number, &code).await;
        assert!(matches!(result, Err(ZeError::Network { .. })), "{result:?}");
        server.join().unwrap();
        remaining.set_nonblocking(true).unwrap();
        assert_eq!(
            remaining.accept().unwrap_err().kind(),
            std::io::ErrorKind::WouldBlock,
            "mutação reenviada"
        );
    }
}

#[test]
fn validates_and_masks_pickup_code() {
    for invalid in ["", "123", "12345", "12A4", "１２３４", " 123"] {
        assert!(matches!(
            PickupCode::new(invalid),
            Err(ZeError::InvalidInput { .. })
        ));
    }
    assert_eq!(
        format!("{:?}", PickupCode::new("0034").unwrap()),
        "PickupCode(***)"
    );
}

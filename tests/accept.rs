use serde_json::{Value, json};
use std::io::{BufRead, BufReader, ErrorKind, Read, Write};
use std::net::{TcpListener, TcpStream};
use ze_delivery_sdk::{AcceptOutcome, Session, ZeClient, ZeError, orders::OrderNumber};

fn read_request(reader: &mut BufReader<&TcpStream>) -> Value {
    let mut headers = String::new();
    while !headers.ends_with("\r\n\r\n") {
        assert!(reader.read_line(&mut headers).unwrap() > 0);
    }
    let mut size = None;
    let mut cookies = Vec::new();
    for line in headers.lines() {
        if let Some((name, value)) = line.split_once(':') {
            if name.eq_ignore_ascii_case("content-length") {
                size = Some(value.trim().parse().unwrap());
            }
            if name.eq_ignore_ascii_case("cookie") {
                cookies.push(value.trim());
            }
        }
    }
    assert_eq!(cookies, ["seu_ze_access_token=A; seu_ze_refresh_token=R"]);
    let mut bytes = vec![0; size.unwrap()];
    reader.read_exact(&mut bytes).unwrap();
    serde_json::from_slice(&bytes).unwrap()
}

async fn accept(response: Option<(u16, Value)>, reuse: bool) -> Result<AcceptOutcome, ZeError> {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let client = ZeClient::with_endpoint(&format!(
        "http://{}/graphql",
        listener.local_addr().unwrap()
    ))
    .unwrap();
    let pending = listener.try_clone().unwrap();
    let server = std::thread::spawn(move || {
        let (stream, _) = listener.accept().unwrap();
        let mut reader = BufReader::new(&stream);
        if reuse {
            assert_eq!(read_request(&mut reader)["operationName"], "sellerStatus");
            let body = r#"{"data":{"seller":{"shop":{}}}}"#;
            write!(
                &stream,
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n{body}",
                body.len()
            )
            .unwrap();
        }
        let request = read_request(&mut reader);
        assert_eq!(request["operationName"], "sellerAcceptOrders");
        assert_eq!(request["variables"], json!({"orderNumbers":["000000001"]}));
        assert_eq!(
            request["query"],
            "mutation sellerAcceptOrders($orderNumbers: [String]!) { acceptOrders(orderNumbers: $orderNumbers) { success orderNumber } }"
        );
        if let Some((status, body)) = response {
            let body = body.to_string();
            write!(&stream,"HTTP/1.1 {status} Fixture\r\nConnection: close\r\nContent-Length: {}\r\n\r\n{body}",body.len()).unwrap();
        }
    });
    let session = Session::from_parts("A".into(), "R".into()).unwrap();
    if reuse {
        client.shop().status(&session).await.unwrap();
    }
    let number = OrderNumber::try_from("000000001".to_owned()).unwrap();
    let result = client.orders().accept(&session, &number).await;
    server.join().unwrap();
    pending.set_nonblocking(true).unwrap();
    assert_eq!(
        pending.accept().unwrap_err().kind(),
        ErrorKind::WouldBlock,
        "conexão adicional após a mutação"
    );
    result
}

#[tokio::test]
async fn reads_acceptance_and_refusal() {
    for (number, success, expected) in [
        (json!(1), true, AcceptOutcome::Accepted),
        (json!("000000001"), false, AcceptOutcome::NotAccepted),
    ] {
        let body = json!({"data":{"acceptOrders":[{"orderNumber":number,"success":success}]}});
        assert_eq!(accept(Some((200, body)), false).await.unwrap(), expected);
    }
}

#[tokio::test]
async fn rejects_ambiguous_responses() {
    for data in [
        json!({}),
        json!({"acceptOrders":{}}),
        json!({"acceptOrders":[]}),
        json!({"acceptOrders":[{"orderNumber":2,"success":true}]}),
        json!({"acceptOrders":[{"orderNumber":"1","success":true}]}),
        json!({"acceptOrders":[{"success":true}]}),
        json!({"acceptOrders":[{"orderNumber":1}]}),
        json!({"acceptOrders":[{"orderNumber":1,"success":"true"}]}),
        json!({"acceptOrders":[{"orderNumber":1,"success":true},{"orderNumber":1,"success":false}]}),
    ] {
        assert!(matches!(
            accept(Some((200, json!({"data":data}))), false).await,
            Err(ZeError::UnexpectedResponse {
                operation: "sellerAcceptOrders"
            })
        ));
    }
}

#[tokio::test]
async fn gives_errors_priority_over_success() {
    let body = json!({"data":{"acceptOrders":[{"orderNumber":1,"success":true}]},"errors":[{"extensions":{"code":"FIXTURE"}}]});
    assert!(matches!(
        accept(Some((200, body)), false).await,
        Err(ZeError::Api(_))
    ));
    assert!(matches!(
        accept(Some((401, json!({}))), false).await,
        Err(ZeError::SessionExpired)
    ));
}

#[tokio::test]
async fn sends_once_after_server_or_connection_failure() {
    assert!(matches!(
        accept(Some((500, json!({}))), false).await,
        Err(ZeError::Unavailable { status: 500 })
    ));
    for reuse in [false, true] {
        assert!(matches!(
            accept(None, reuse).await,
            Err(ZeError::Network { .. })
        ));
    }
}

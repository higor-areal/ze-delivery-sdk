use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use ze_delivery_sdk::{
    Session, ZeClient, ZeError,
    orders::{ActiveOrders, DeliveryType, Money, OrderStatus, PaymentType},
};

async fn active(data: Value) -> Result<ActiveOrders, ZeError> {
    reply(200, json!({"data":data})).await
}

async fn reply(status: u16, envelope: Value) -> Result<ActiveOrders, ZeError> {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let client = ZeClient::with_endpoint(&format!(
        "http://{}/graphql",
        listener.local_addr().unwrap()
    ))
    .unwrap();
    let handle = std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let mut reader = BufReader::new(&stream);
        let mut length = None;
        for line in reader.by_ref().lines() {
            let line = line.unwrap();
            if line.is_empty() {
                break;
            }
            if let Some(size) = line.to_ascii_lowercase().strip_prefix("content-length: ") {
                length = Some(size.parse().unwrap());
            }
        }
        let mut bytes = vec![0; length.unwrap()];
        reader.read_exact(&mut bytes).unwrap();
        let request: Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(request["operationName"], "sellerActiveOrders");
        assert_eq!(
            request["variables"],
            json!({"search":null,"deliveryType":null})
        );
        let query = request["query"].as_str().unwrap();
        assert!(!query.contains("document") && !query.contains("email"));
        let body = envelope.to_string();
        write!(
            stream,
            "HTTP/1.1 {status} Fixture\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        )
        .unwrap();
    });
    let result = client
        .orders()
        .active(&Session::from_parts("a".into(), "r".into()).unwrap())
        .await;
    handle.join().unwrap();
    result
}

#[tokio::test]
async fn reads_full_partial_and_empty_orders() {
    assert!(
        active(json!({"activeOrders":[]}))
            .await
            .unwrap()
            .orders
            .is_empty()
    );
    let orders=active(json!({"activeOrders":[{"number":"001","status":"TRANSFERED","date":"2026-12-24","totalPrice":12.34,"customer":{"name":"Nome fictício"},"delivery":{"type":"NEW","address":{"street":"Rua fictícia"}},"payment":[{"type":"NEW_PAY"}]}, {"number":"002","status":"NEW_STATUS"},{"number":"003"}]})).await.unwrap();
    let orders = orders.orders;
    let first = &orders[0];
    assert_eq!(first.number.as_str(), "001");
    assert_eq!(first.status, Some(OrderStatus::Transfered));
    assert_eq!(first.total_price.as_ref().unwrap().cents(), 1234);
    let delivery = first.delivery.as_ref().unwrap();
    assert_eq!(
        delivery.delivery_type,
        Some(DeliveryType::Unknown("NEW".into()))
    );
    assert_eq!(
        first.payment.as_ref().unwrap()[0]
            .as_ref()
            .unwrap()
            .payment_type,
        Some(PaymentType::Unknown("NEW_PAY".into()))
    );
    let address = delivery.address.as_ref().unwrap();
    let customer = first.customer.as_ref().unwrap();
    assert_eq!(address.street.as_deref(), Some("Rua fictícia"));
    assert_eq!(customer.name.as_deref(), Some("Nome fictício"));
    let debug = format!("{first:?}{customer:?}{address:?}{delivery:?}");
    assert!(!debug.contains("fictíc"));
    assert_eq!(
        orders[1].status,
        Some(OrderStatus::Unknown("NEW_STATUS".into()))
    );
    assert!(orders[2].status.is_none());
}

#[tokio::test]
async fn rejects_missing_list_and_invalid_order() {
    for data in [
        json!({}),
        json!({"activeOrders":{}}),
        json!({"activeOrders":null}),
    ] {
        assert!(matches!(
            active(data).await,
            Err(ZeError::UnexpectedResponse {
                operation: "sellerActiveOrders"
            })
        ));
    }
}

#[test]
fn exact_cents() {
    for invalid in ["-1", "1.001", "92233720368547758.08", "1e300"] {
        assert!(serde_json::from_str::<Money>(invalid).is_err());
    }
    for (raw, cents) in [
        ("92233720368547758", 9223372036854775800),
        ("1e-2", 1),
        ("2.300", 230),
    ] {
        assert_eq!(serde_json::from_str::<Money>(raw).unwrap().cents(), cents);
    }
}

/// regressão: campos inválidos não descartam pedidos legíveis.
#[tokio::test]
async fn regression_partial_list() {
    let result=active(json!({"activeOrders":[{"number":"ok"},{"number":22,"date":3,"totalPrice":57.980000000000004,"payment":[null,{"type":"PIX"}]},null,{"number":" "}] })).await;
    let result = result.unwrap();
    assert_eq!(result.unreadable, 2);
    assert_eq!(result.orders.len(), 2);
    let order = &result.orders[1];
    assert_eq!(order.number.as_str(), "22");
    assert!(!format!("{:?}", order.number).contains("22"));
    assert!(order.date.is_none());
    assert_eq!(order.total_price.as_ref().unwrap().cents(), 5798);
    let payments = order.payment.as_ref().unwrap();
    assert!(payments[0].is_none());
    assert_eq!(
        payments[1].as_ref().unwrap().payment_type,
        Some(PaymentType::Pix)
    );
}

/// regressão: código explícito de schema prevalece sobre a mensagem.
#[tokio::test]
async fn regression_error_code_priority() {
    let result = reply(
        200,
        json!({"data":{"error":{"code":"GQL_0001","title":"invalid token in query"}}}),
    )
    .await;
    assert!(matches!(result, Err(ZeError::Api(_))), "{result:?}");
}

/// regressão: HTTP 400 pode transportar código de sessão expirada.
#[tokio::test]
async fn regression_bad_request_auth() {
    let result = reply(
        400,
        json!({"errors":[{"extensions":{"code":"UNAUTHENTICATED"}}]}),
    )
    .await;
    assert!(matches!(result, Err(ZeError::SessionExpired)), "{result:?}");
}

#[tokio::test]
async fn invalid_optional_fields_are_absent() {
    for total in [json!(1.234), json!(-1), json!("10.50"), json!(1e300)] {
        let result=active(json!({"activeOrders":[{"number":"x","totalPrice":total,"status":2,"delivery":{"address":"street","type":2},"payment":{},"customer":{"name":[]} }]})).await.unwrap();
        assert_eq!(result.unreadable, 0);
        let order = &result.orders[0];
        assert!(order.total_price.is_none() && order.status.is_none() && order.payment.is_none());
        assert!(order.customer.as_ref().unwrap().name.is_none());
        let delivery = order.delivery.as_ref().unwrap();
        assert!(delivery.address.is_none() && delivery.delivery_type.is_none());
    }
}

#[tokio::test]
async fn distinguishes_authentication_and_other_api_errors() {
    for (status, envelope, expired) in [
        (
            200,
            json!({"data":{"error":{"title":"token expired"}}}),
            true,
        ),
        (200, json!({"errors":[{"message":"invalid token"}]}), true),
        (
            200,
            json!({"data":{"error":{"title":"other error"}}}),
            false,
        ),
        (
            200,
            json!({"data":{"error":{"type":"FORBIDDEN","title":"not authorized"}}}),
            false,
        ),
        (
            400,
            json!({"data":{"error":{"title":"token expired"}}}),
            false,
        ),
    ] {
        let err = reply(status, envelope).await.unwrap_err();
        if expired {
            assert!(matches!(err, ZeError::SessionExpired));
        } else {
            assert!(matches!(err, ZeError::Api(_)));
        }
    }
    assert!(matches!(
        reply(403, json!({"errors":[{}]})).await,
        Err(ZeError::HttpStatus { status: 403 })
    ));
}

#[test]
fn decodes_all_known_wire_values() {
    use OrderStatus::*;
    for (wire, expected) in [
        ("PENDING", Pending),
        ("TRANSFERED", Transfered),
        ("POC_ACCEPTED", PocAccepted),
        ("DM_PICKED_UP", DmPickedUp),
        ("DM_EN_ROUTE", DmEnRoute),
        ("DM_DELIVERED", DmDelivered),
        ("DELIVERED", Delivered),
        ("USER_CANCELLED", UserCancelled),
        ("POC_EXPIRED", PocExpired),
        ("POC_ABANDONED", PocAbandoned),
        ("DM_CANCELLATION_REQUEST", DmCancellationRequest),
        ("SUSPECT", Suspect),
    ] {
        assert_eq!(OrderStatus::from(wire.to_owned()), expected);
    }
    for (wire, expected) in [
        ("RECEIVE", DeliveryType::Receive),
        ("TURBO", DeliveryType::Turbo),
        ("SCHEDULED", DeliveryType::Scheduled),
        ("PICKUP", DeliveryType::Pickup),
    ] {
        assert_eq!(DeliveryType::from(wire.to_owned()), expected);
    }
    for (wire, expected) in [
        ("PIX", PaymentType::Pix),
        ("CASH", PaymentType::Cash),
        ("CREDIT_CARD", PaymentType::CreditCard),
        ("ONLINE_PAYMENT", PaymentType::OnlinePayment),
        ("NUPAY", PaymentType::Nupay),
    ] {
        assert_eq!(PaymentType::from(wire.to_owned()), expected);
    }
}

#[test]
fn consumer_can_read_tagged_and_untagged_floats() {
    #[derive(serde::Deserialize)]
    #[serde(untagged)]
    enum NumberOrText {
        Number(f64),
        Text(String),
    }
    #[derive(serde::Deserialize)]
    #[serde(tag = "kind")]
    enum Tagged {
        Amount { value: f64 },
    }
    assert!(matches!(
        serde_json::from_str("1.5"),
        Ok(NumberOrText::Number(1.5))
    ));
    assert!(matches!(serde_json::from_str("\"x\""),Ok(NumberOrText::Text(s)) if s=="x"));
    assert!(matches!(
        serde_json::from_str(r#"{"kind":"Amount","value":1.5}"#),
        Ok(Tagged::Amount { value: 1.5 })
    ));
}

/// regressão: o ruído de float após um desconto não apaga o total.
#[test]
fn regression_discounted_total_noise() {
    for (raw, cents) in [
        ("149.0100000000001", 14901),
        ("53.880000000000166", 5388),
        ("10.200000000000017", 1020),
    ] {
        let total = serde_json::from_str::<Money>(raw).ok();
        assert_eq!(total.map(|total| total.cents()), Some(cents), "total {raw}");
    }
    for raw in ["1.234", "1.001", "1.005", "12.3401"] {
        assert!(serde_json::from_str::<Money>(raw).is_err(), "total {raw}");
    }
}

#[tokio::test]
async fn reads_delivery_code_without_exposing_it_in_debug() {
    for (raw, expected) in [
        (json!("0123"), Some("0123")),
        (json!(123), Some("0123")),
        (json!("12345"), None),
        (json!("12a4"), None),
        (json!(12345), None),
        (Value::Null, None),
    ] {
        let result = active(
            json!({"activeOrders":[{"number":"001","delivery":{"type":"PICKUP","code":raw}}]}),
        )
        .await
        .unwrap();
        let delivery = result.orders[0].delivery.as_ref().unwrap();
        assert_eq!(delivery.delivery_type, Some(DeliveryType::Pickup));
        assert_eq!(delivery.code.as_deref(), expected);
        assert!(!format!("{delivery:?}").contains("0123"));
    }
}

use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use ze_delivery_sdk::{
    Session, ZeClient, ZeError,
    orders::{DeliveryType, OrderDetail, OrderNumber, OrderStatus, PaymentType},
};

async fn detail(status: u16, data: Value) -> Result<OrderDetail, ZeError> {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let client = ZeClient::with_endpoint(&format!(
        "http://{}/graphql",
        listener.local_addr().unwrap()
    ))
    .unwrap();
    let server = std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let mut reader = BufReader::new(&stream);
        let mut headers = String::new();
        while !headers.ends_with("\r\n\r\n") {
            assert!(reader.read_line(&mut headers).unwrap() > 0);
        }
        let lower = headers.to_ascii_lowercase();
        assert!(lower.starts_with("post /graphql http/1.1"));
        assert!(
            lower
                .lines()
                .any(|line| line == "cookie: seu_ze_access_token=a; seu_ze_refresh_token=r")
        );
        let size = lower
            .lines()
            .find_map(|line| line.strip_prefix("content-length: "))
            .unwrap()
            .parse()
            .unwrap();
        let mut bytes = vec![0; size];
        reader.read_exact(&mut bytes).unwrap();
        let request: Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(request["operationName"], "sellerOrderDetail");
        assert_eq!(request["variables"], json!({"number":"001"}));
        let query = request["query"]
            .as_str()
            .unwrap()
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        assert_eq!(
            query,
            "query sellerOrderDetail($number: String!) { sellerOrderDetail(number: $number) { number date status customer { name } items { name amount unitPrice totalPrice } charging { subTotal discount shippingFee total } statusHistories { status date } delivery { type code address { street complement province neighborhood city } } payment { type } } }"
        );
        let body = json!({"data":data}).to_string();
        write!(
            stream,
            "HTTP/1.1 {status} Fixture\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        )
        .unwrap();
    });
    let result = client
        .orders()
        .detail(
            &Session::from_parts("a".into(), "r".into()).unwrap(),
            &OrderNumber::try_from("001".to_owned()).unwrap(),
        )
        .await;
    server.join().unwrap();
    result
}

#[tokio::test]
async fn complete_detail() {
    let order=detail(200,json!({"sellerOrderDetail":{
        "number":"001","date":"2026-01-01","status":"DM_EN_ROUTE","customer":{"name":"Pessoa fictícia"},
        "delivery":{"type":"RECEIVE","address":{"street":"Rua fictícia"}},"payment":[{"type":"PIX"}],
        "items":[{"name":"Produto fictício","amount":2,"unitPrice":4.5,"totalPrice":9}],
        "charging":{"subTotal":9,"discount":1,"shippingFee":2.10,"total":10.100000000000001},
        "statusHistories":[{"date":"primeira","status":"TRANSFERED"},{"date":"segunda","status":"FUTURE"}]
    }})).await.unwrap();
    assert!(!format!("{order:?}").contains("fictícia"));
    assert_eq!(order.number.as_str(), "001");
    assert_eq!(order.date.as_deref(), Some("2026-01-01"));
    assert_eq!(order.status, Some(OrderStatus::DmEnRoute));
    assert_eq!(
        order.customer.unwrap().name.as_deref(),
        Some("Pessoa fictícia")
    );
    let delivery = order.delivery.unwrap();
    assert_eq!(delivery.delivery_type, Some(DeliveryType::Receive));
    assert_eq!(
        delivery.address.unwrap().street.as_deref(),
        Some("Rua fictícia")
    );
    assert_eq!(
        order.payment.unwrap()[0].as_ref().unwrap().payment_type,
        Some(PaymentType::Pix)
    );
    let items = order.items.unwrap();
    assert_eq!(items.unreadable, 0);
    assert_eq!(items.entries.len(), 1);
    let item = items.entries.into_iter().next().unwrap();
    assert_eq!(item.name.as_deref(), Some("Produto fictício"));
    assert_eq!(item.amount, Some(2));
    assert_eq!(item.unit_price.unwrap().cents(), 450);
    assert_eq!(item.total_price.unwrap().cents(), 900);
    let charging = order.charging.unwrap();
    assert_eq!(charging.sub_total.unwrap().cents(), 900);
    assert_eq!(charging.discount.unwrap().cents(), 100);
    assert_eq!(charging.shipping_fee.unwrap().cents(), 210);
    assert_eq!(charging.total.unwrap().cents(), 1010);
    let events = order.status_histories.unwrap();
    assert_eq!(events.unreadable, 0);
    assert_eq!(events.entries[0].status, Some(OrderStatus::Transfered));
    assert_eq!(events.entries[1].date.as_deref(), Some("segunda"));
    assert_eq!(
        events.entries[1].status,
        Some(OrderStatus::Unknown("FUTURE".into()))
    );
}

#[tokio::test]
async fn partial_and_empty_detail() {
    let order=detail(200,json!({"sellerOrderDetail":{"number":1,"status":"NEW","delivery":{"address":null},"items":[null,{},{"amount":"2","name":"produto","unitPrice":1.234}],"statusHistories":[null,{"status":42},{"date":"data"}],"charging":{"discount":-1}}})).await.unwrap();
    assert_eq!(order.status, Some(OrderStatus::Unknown("NEW".into())));
    assert!(order.delivery.unwrap().address.is_none());
    let items = order.items.unwrap();
    assert_eq!(items.unreadable, 2);
    assert_eq!(items.entries.len(), 1);
    assert!(items.entries[0].amount.is_none() && items.entries[0].unit_price.is_none());
    let events = order.status_histories.unwrap();
    assert_eq!(events.unreadable, 2);
    assert_eq!(events.entries.len(), 1);
    assert!(events.entries[0].status.is_none());
    assert!(order.charging.unwrap().discount.is_none());
    let empty = detail(
        200,
        json!({"sellerOrderDetail":{"number":"001","items":[],"statusHistories":"inválido"}}),
    )
    .await
    .unwrap();
    assert!(empty.items.unwrap().entries.is_empty());
    assert!(empty.status_histories.is_none() && empty.customer.is_none());
}

#[tokio::test]
async fn missing_order_and_expired_session() {
    for data in [
        json!({}),
        json!({"sellerOrderDetail":null}),
        json!({"sellerOrderDetail":{"number":" "}}),
    ] {
        assert!(matches!(
            detail(200, data).await,
            Err(ZeError::UnexpectedResponse {
                operation: "sellerOrderDetail"
            })
        ));
    }
    assert!(matches!(
        detail(401, json!(null)).await,
        Err(ZeError::SessionExpired)
    ));
}

/// regressão: o detalhe de outro pedido não é aceito.
#[tokio::test]
async fn regression_other_order_detail() {
    for number in [json!("999"), json!(999), json!("1")] {
        let result = detail(200, json!({"sellerOrderDetail":{"number":number}})).await;
        assert!(
            matches!(
                result,
                Err(ZeError::UnexpectedResponse {
                    operation: "sellerOrderDetail"
                })
            ),
            "número {number}"
        );
    }
}

#[tokio::test]
async fn keeps_single_field_entries_and_masks_them() {
    let order = detail(
        200,
        json!({"sellerOrderDetail":{
            "number":"001",
            "items":[{"amount":1},{"unitPrice":1},{"totalPrice":1},{"name":"Produto fictício"}],
            "statusHistories":[{"status":"PENDING"}]
        }}),
    )
    .await
    .unwrap();
    assert!(order.charging.is_none());
    let items = order.items.unwrap();
    assert_eq!((items.entries.len(), items.unreadable), (4, 0));
    assert!(!format!("{items:?}").contains("fictíc"));
    let events = order.status_histories.unwrap();
    assert_eq!((events.entries.len(), events.unreadable), (1, 0));
}

use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use ze_delivery_sdk::{
    Session, ZeClient, ZeError,
    history::{OrderHistory, Period},
    orders::{DeliveryType, OrderStatus, PaymentType},
};

fn period() -> Period {
    Period {
        start: "2026-12-23T09:00:00.000Z".into(),
        end: "2026-12-24T08:59:59.000Z".into(),
    }
}

async fn history(status: u16, envelope: Value, page: u32) -> Result<OrderHistory, ZeError> {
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
        let size = headers
            .to_ascii_lowercase()
            .lines()
            .find_map(|line| line.strip_prefix("content-length: ").map(str::to_owned))
            .unwrap()
            .parse()
            .unwrap();
        let mut bytes = vec![0; size];
        reader.read_exact(&mut bytes).unwrap();
        let request: Value = serde_json::from_slice(&bytes).unwrap();
        assert!(
            headers
                .to_ascii_lowercase()
                .contains("cookie: seu_ze_access_token=a; seu_ze_refresh_token=r\r\n"),
            "Cookie da sessão ausente"
        );
        assert_eq!(request["operationName"], "sellerOrderHistory");
        assert_eq!(
            request["variables"],
            json!({
                "pagination": {"page": page, "perPage": 50},
                "period": {"start": "2026-12-23T09:00:00.000Z", "end": "2026-12-24T08:59:59.000Z"},
                "filter": {
                    "orderStatus": [], "ratings": [], "courierEmail": "",
                    "paymentMethods": [], "deliveryTypes": []
                }
            })
        );
        let query = request["query"]
            .as_str()
            .unwrap()
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        assert_eq!(
            query,
            "query sellerOrderHistory($pagination: PaginationInput!, $period: PeriodInput!, $filter: OrderHistoryFilterInput) { orderHistory(pagination: $pagination, period: $period, filter: $filter) { number date status customer { name } delivery { type } payment { type } charging { discount total } rating { value } } }"
        );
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
        .history(
            &Session::from_parts("a".into(), "r".into()).unwrap(),
            &period(),
            page,
        )
        .await;
    server.join().unwrap();
    result
}

async fn list(entries: Value) -> OrderHistory {
    history(200, json!({"data":{"orderHistory":entries}}), 1)
        .await
        .unwrap()
}

#[tokio::test]
async fn reads_a_page_with_orders() {
    let result = history(
        200,
        json!({"data":{"orderHistory":[{
            "number":"001","date":"2026-12-23T10:00:00.000Z","status":"DELIVERED",
            "customer":{"name":"Pessoa fictícia"},"delivery":{"type":"PICKUP"},
            "payment":[{"type":"PIX"}],"charging":{"discount":1.5,"total":57.980000000000004},
            "rating":{"value":5}
        },{
            "number":2,"status":"FUTURE","delivery":{"type":"NEW"},"date":3,
            "charging":{"discount":"1","total":-1},"rating":{"value":"bom"}
        }]}}),
        2,
    )
    .await
    .unwrap();
    assert_eq!(result.unreadable, 0);
    let [first, second] = result.orders.as_slice() else {
        panic!("esperados dois pedidos");
    };
    assert_eq!(first.number.as_str(), "001");
    assert_eq!(first.date.as_deref(), Some("2026-12-23T10:00:00.000Z"));
    assert_eq!(first.status, Some(OrderStatus::Delivered));
    assert_eq!(first.delivery_type, Some(DeliveryType::Pickup));
    assert_eq!(
        first.payment.as_ref().unwrap()[0]
            .as_ref()
            .unwrap()
            .payment_type,
        Some(PaymentType::Pix)
    );
    assert_eq!(first.discount.as_ref().unwrap().cents(), 150);
    assert_eq!(first.total.as_ref().unwrap().cents(), 5798);
    assert_eq!(first.rating, Some(5.0));
    assert_eq!(
        first.customer.as_ref().unwrap().name.as_deref(),
        Some("Pessoa fictícia")
    );
    assert_eq!(second.number.as_str(), "2");
    assert_eq!(second.status, Some(OrderStatus::Unknown("FUTURE".into())));
    assert_eq!(
        second.delivery_type,
        Some(DeliveryType::Unknown("NEW".into()))
    );
    assert!(second.date.is_none() && second.payment.is_none() && second.customer.is_none());
    assert!(second.discount.is_none() && second.total.is_none() && second.rating.is_none());
}

#[tokio::test]
async fn keeps_a_decimal_rating() {
    let result = list(json!([{"number":"001","rating":{"value":4.5}}])).await;
    assert_eq!(result.orders[0].rating, Some(4.5));
}

#[tokio::test]
async fn reads_an_empty_page() {
    let result = list(json!([])).await;
    assert!(result.orders.is_empty());
    assert_eq!(result.unreadable, 0);
}

#[tokio::test]
async fn counts_unreadable_orders() {
    let result =
        list(json!([null, {"status":"DELIVERED"}, {"number":" "}, {"number":"001"}])).await;
    assert_eq!(result.unreadable, 3);
    assert_eq!(result.orders.len(), 1);
}

#[tokio::test]
async fn rejects_a_missing_or_invalid_list() {
    for data in [
        json!({}),
        json!({"orderHistory":null}),
        json!({"orderHistory":{}}),
    ] {
        assert!(matches!(
            history(200, json!({"data":data}), 1).await,
            Err(ZeError::UnexpectedResponse {
                operation: "sellerOrderHistory"
            })
        ));
    }
}

#[tokio::test]
async fn reports_a_period_refused_by_the_server() {
    let refusal = json!({"errors":[{"message":"Período fictício recusado","extensions":{"code":"BAD_USER_INPUT"}}]});
    for status in [200, 400] {
        assert!(matches!(
            history(status, refusal.clone(), 1).await,
            Err(ZeError::Api(errors)) if errors[0].code.as_deref() == Some("BAD_USER_INPUT")
        ));
    }
}

#[tokio::test]
async fn reports_an_expired_session() {
    assert!(matches!(
        history(401, json!({}), 1).await,
        Err(ZeError::SessionExpired)
    ));
    assert!(matches!(
        history(
            200,
            json!({"errors":[{"extensions":{"code":"UNAUTHENTICATED"}}]}),
            1
        )
        .await,
        Err(ZeError::SessionExpired)
    ));
}

#[tokio::test]
async fn rejects_page_zero_without_calling_the_server() {
    // Porta 9 sem servidor: uma chamada resultaria em erro de rede.
    let client = ZeClient::with_endpoint("http://127.0.0.1:9/graphql").unwrap();
    let session = Session::from_parts("a".into(), "r".into()).unwrap();
    assert!(matches!(
        client.orders().history(&session, &period(), 0).await,
        Err(ZeError::InvalidInput { field: "page" })
    ));
}

#[tokio::test]
async fn hides_personal_data_in_debug() {
    let result = list(json!([{
        "number":"987654321","customer":{"name":"Pessoa fictícia","document":"00000000000","email":"pessoa@example.invalid"},
        "courierEmail":"entregador@example.invalid"
    }]))
    .await;
    let debug = format!(
        "{result:?}{:?}{:?}",
        result.orders[0], result.orders[0].customer
    );
    for private in ["987654321", "fictícia", "00000000000", "example.invalid"] {
        assert!(!debug.contains(private), "Debug expôs dado pessoal");
    }
}

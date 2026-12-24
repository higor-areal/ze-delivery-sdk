use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use ze_delivery_sdk::{ProductFilter, Session, ZeClient, ZeError, products::ProductPage};

fn session() -> Session {
    Session::from_parts("a".into(), "r".into()).unwrap()
}

async fn list(
    filter: ProductFilter,
    expected_filters: Value,
    status: u16,
    body: Value,
) -> Result<ProductPage, ZeError> {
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
        assert_eq!(request["operationName"], "sellerProductInventory");
        assert_eq!(
            request["variables"],
            json!({"filters":expected_filters,"pagination":{"page":2,"perPage":50}})
        );
        let query = request["query"]
            .as_str()
            .unwrap()
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        assert_eq!(
            query,
            "query sellerProductInventory($filters: ProductInventoryFiltersInput!, $pagination: PaginationInput!) { productInventory(filters: $filters, pagination: $pagination) { items { productVariantId externalCode name isAvailable pricing { consumerPrice } } } }"
        );
        let body = body.to_string();
        write!(
            stream,
            "HTTP/1.1 {status} Fixture\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        )
        .unwrap();
    });
    let result = client.products().list(&session(), filter, 2).await;
    server.join().unwrap();
    result
}

#[tokio::test]
async fn sends_each_filter_and_reads_an_empty_page() {
    for (filter, expected) in [
        (ProductFilter::Available, json!({"availableDays":7})),
        (ProductFilter::Unavailable, json!({"unavailableDays":7})),
        (ProductFilter::All, json!({})),
    ] {
        let body = json!({"data":{"productInventory":{"items":[],"paginationInfo":{"total":99}}}});
        let result = list(filter, expected, 200, body).await.unwrap();
        assert!(result.items.is_empty());
        assert_eq!(result.unreadable, 0);
    }
}

#[tokio::test]
async fn reads_products_and_counts_unusable_ids() {
    let body = json!({"data":{"productInventory":{"items":[
        {"productVariantId":"001","name":"Produto fictício","externalCode":"SKU-X","isAvailable":false,"pricing":{"consumerPrice":12.34}},
        null, {}, {"productVariantId":23}, {"productVariantId":" "}, {"productVariantId":""},
        {"productVariantId":"002","externalCode":null,"isAvailable":true,"pricing":{"consumerPrice":"inválido"}}
    ]}}});
    let page = list(ProductFilter::All, json!({}), 200, body)
        .await
        .unwrap();
    assert_eq!(page.unreadable, 5);
    let [first, second] = page.items.as_slice() else {
        panic!("esperados dois produtos legíveis")
    };
    assert_eq!(first.product_variant_id, "001");
    assert_eq!(first.external_code.as_deref(), Some("SKU-X"));
    assert_eq!(first.name.as_deref(), Some("Produto fictício"));
    assert_eq!(first.is_available, Some(false));
    assert_eq!(first.consumer_price.as_ref().unwrap().cents(), 1234);
    assert_eq!(second.product_variant_id, "002");
    assert_eq!(second.is_available, Some(true));
    assert!(
        second.name.is_none() && second.external_code.is_none() && second.consumer_price.is_none()
    );
}

#[tokio::test]
async fn keeps_the_original_id_and_unknown_availability() {
    let body = json!({"data":{"productInventory":{"items":[{"productVariantId":" 003 "}]}}});
    let page = list(ProductFilter::All, json!({}), 200, body)
        .await
        .unwrap();
    assert_eq!(page.items[0].product_variant_id, " 003 ");
    assert_eq!(page.items[0].is_available, None);
}

#[tokio::test]
async fn rejects_missing_or_invalid_items() {
    for inventory in [
        json!(null),
        json!({}),
        json!({"items":null}),
        json!({"items":{}}),
    ] {
        let body = json!({"data":{"productInventory":inventory}});
        assert!(matches!(
            list(ProductFilter::All, json!({}), 200, body).await,
            Err(ZeError::UnexpectedResponse {
                operation: "sellerProductInventory"
            })
        ));
    }
}

#[tokio::test]
async fn reports_expired_session() {
    for (status, body) in [
        (401, json!({})),
        (
            200,
            json!({"errors":[{"extensions":{"code":"UNAUTHENTICATED"}}]}),
        ),
    ] {
        assert!(matches!(
            list(ProductFilter::All, json!({}), status, body).await,
            Err(ZeError::SessionExpired)
        ));
    }
}

#[tokio::test]
async fn rejects_page_zero_without_connecting() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let client = ZeClient::with_endpoint(&format!(
        "http://{}/graphql",
        listener.local_addr().unwrap()
    ))
    .unwrap();
    assert!(matches!(
        client
            .products()
            .list(&session(), ProductFilter::All, 0)
            .await,
        Err(ZeError::InvalidInput { field: "page" })
    ));
    assert_eq!(
        listener.accept().unwrap_err().kind(),
        std::io::ErrorKind::WouldBlock
    );
}

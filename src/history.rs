use crate::orders::{
    ActiveOrder, Customer, DeliveryType, Money, OrderNumber, OrderStatus, Payment, money,
};
use crate::{Orders, Session, ZeError};
use serde_json::{Value, json};
use std::fmt;

const QUERY: &str = "query sellerOrderHistory($pagination: PaginationInput!, $period: PeriodInput!, $filter: OrderHistoryFilterInput) {
    orderHistory(pagination: $pagination, period: $period, filter: $filter) {
        number date status customer { name }
        delivery { type }
        payment { type }
        charging { discount total }
        rating { value }
    }
}";

const PER_PAGE: u32 = 50;

/// Início e fim em texto ISO 8601 UTC, como `2026-12-23T09:00:00.000Z`.
/// O SDK envia o texto sem alterar; a validação fica com o Zé.
#[derive(Debug)]
pub struct Period {
    pub start: String,
    pub end: String,
}

#[derive(Debug, Default)]
pub struct OrderHistory {
    pub orders: Vec<HistoryOrder>,
    pub unreadable: usize,
}

pub struct HistoryOrder {
    pub number: OrderNumber,
    pub date: Option<String>,
    pub status: Option<OrderStatus>,
    pub delivery_type: Option<DeliveryType>,
    pub payment: Option<Vec<Option<Payment>>>,
    pub discount: Option<Money>,
    pub total: Option<Money>,
    /// Nota do pedido. A escala de `rating.value` não está confirmada.
    pub rating: Option<f64>,
    pub customer: Option<Customer>,
}

impl fmt::Debug for HistoryOrder {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("HistoryOrder(***)")
    }
}

impl HistoryOrder {
    fn parse(value: &Value) -> Option<Self> {
        let common = ActiveOrder::parse(value)?;
        let charging = &value["charging"];
        Some(Self {
            number: common.number,
            date: common.date,
            status: common.status,
            delivery_type: common.delivery.and_then(|delivery| delivery.delivery_type),
            payment: common.payment,
            discount: money(&charging["discount"]),
            total: money(&charging["total"]),
            rating: value["rating"]["value"].as_f64(),
            customer: common.customer,
        })
    }
}

impl Orders<'_> {
    /// Consulta uma página do histórico, com 50 pedidos, a partir da página 1.
    /// Avance até vir uma página sem pedidos legíveis e sem ilegíveis.
    pub async fn history(
        &self,
        session: &Session,
        period: &Period,
        page: u32,
    ) -> Result<OrderHistory, ZeError> {
        if page == 0 {
            return Err(ZeError::InvalidInput { field: "page" });
        }
        // Listas e texto vazios não filtram: vêm todos os status e tipos.
        let variables = json!({
            "pagination": {"page": page, "perPage": PER_PAGE},
            "period": {"start": period.start, "end": period.end},
            "filter": {
                "orderStatus": [], "ratings": [], "courierEmail": "",
                "paymentMethods": [], "deliveryTypes": []
            }
        });
        let mut data = self
            .0
            .query("sellerOrderHistory", QUERY, variables, session)
            .await?;
        let Value::Array(entries) = data["orderHistory"].take() else {
            return Err(ZeError::UnexpectedResponse {
                operation: "sellerOrderHistory",
            });
        };
        let mut result = OrderHistory::default();
        for entry in entries {
            if let Some(order) = HistoryOrder::parse(&entry) {
                result.orders.push(order);
            } else {
                result.unreadable += 1;
            }
        }
        Ok(result)
    }
}

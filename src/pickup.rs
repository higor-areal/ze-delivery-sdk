use crate::{Orders, Session, ZeError, orders::OrderNumber};
use serde_json::json;
use std::fmt;
use zeroize::Zeroizing;

const OPERATION: &str = "RegisterDeliveryWithCode";
const MUTATION: &str =
    "mutation RegisterDeliveryWithCode($orderNumber: String!, $deliveryCode: String!) {
    registerDeliveryWithCode(orderNumber: $orderNumber, deliveryCode: $deliveryCode) {
        ok attempt attemptLimit messages { category target key args }
    }
}";

pub struct PickupCode(Zeroizing<String>);

impl PickupCode {
    pub fn new(value: impl Into<String>) -> Result<Self, ZeError> {
        let value = Zeroizing::new(value.into());
        if value.len() != 4 || !value.bytes().all(|c| c.is_ascii_digit()) {
            return Err(ZeError::InvalidInput {
                field: "delivery_code",
            });
        }
        Ok(Self(value))
    }
}

impl fmt::Debug for PickupCode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("PickupCode(***)")
    }
}

#[derive(Debug)]
#[must_use = "a recusa chega como Ok(Refused); verifique o resultado"]
pub enum PickupOutcome {
    Confirmed(PickupDetails),
    Refused(PickupDetails),
}

#[derive(Debug)]
pub struct PickupDetails {
    pub attempt: Option<u64>,
    pub attempt_limit: Option<u64>,
    pub messages: Vec<PickupMessage>,
}

#[derive(Debug)]
pub struct PickupMessage {
    pub category: Option<String>,
    pub key: Option<String>,
}

impl Orders<'_> {
    /// Confirma a retirada. Se o resultado for desconhecido, consulte o pedido antes de repetir.
    pub async fn confirm_pickup(
        &self,
        session: &Session,
        number: &OrderNumber,
        code: &PickupCode,
    ) -> Result<PickupOutcome, ZeError> {
        let variables = json!({"orderNumber":number.as_str(),"deliveryCode":code.0.as_str()});
        let data = self
            .0
            .query(OPERATION, MUTATION, variables, session)
            .await?;
        let result = &data["registerDeliveryWithCode"];
        let ok = result["ok"].as_bool().ok_or(ZeError::UnexpectedResponse {
            operation: OPERATION,
        })?;
        let messages = result["messages"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|m| m.is_object())
            .map(|m| PickupMessage {
                category: m["category"].as_str().map(str::to_owned),
                key: m["key"].as_str().map(str::to_owned),
            })
            .collect();
        let details = PickupDetails {
            attempt: result["attempt"].as_u64(),
            attempt_limit: result["attemptLimit"].as_u64(),
            messages,
        };
        Ok(if ok {
            PickupOutcome::Confirmed(details)
        } else {
            PickupOutcome::Refused(details)
        })
    }
}

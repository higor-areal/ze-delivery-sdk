use crate::{Orders, Session, ZeError, orders::OrderNumber};
use serde_json::json;

const OPERATION: &str = "sellerAcceptOrders";
const MUTATION: &str = "mutation sellerAcceptOrders($orderNumbers: [String]!) { acceptOrders(orderNumbers: $orderNumbers) { success orderNumber } }";

#[must_use = "verifique se o Zé aceitou o pedido"]
#[derive(Debug, PartialEq, Eq)]
pub enum AcceptOutcome {
    Accepted,
    NotAccepted,
}

impl Orders<'_> {
    /// Solicita o aceite de um pedido. Consulte o status em caso de recusa
    /// ou resultado desconhecido antes de decidir sobre outra tentativa.
    pub async fn accept(
        &self,
        session: &Session,
        number: &OrderNumber,
    ) -> Result<AcceptOutcome, ZeError> {
        let data = self
            .0
            .query(
                OPERATION,
                MUTATION,
                json!({"orderNumbers":[number.as_str()]}),
                session,
            )
            .await?;
        let unexpected = ZeError::UnexpectedResponse {
            operation: OPERATION,
        };
        let Some([entry]) = data["acceptOrders"].as_array().map(Vec::as_slice) else {
            return Err(unexpected);
        };
        let returned = &entry["orderNumber"];
        let matches = match returned.as_u64() {
            Some(integer) => number.as_str().parse() == Ok(integer),
            None => returned.as_str() == Some(number.as_str()),
        };
        if !matches {
            return Err(unexpected);
        }
        match entry["success"].as_bool() {
            Some(true) => Ok(AcceptOutcome::Accepted),
            Some(false) => Ok(AcceptOutcome::NotAccepted),
            None => Err(unexpected),
        }
    }
}

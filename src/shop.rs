use crate::{Session, ZeClient, ZeError};
use serde::Deserialize;
use serde_json::json;

pub struct Shop<'a>(pub(crate) &'a ZeClient);

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ShopStatus {
    pub is_open: Option<bool>,
    pub is_time_inside_working: Option<bool>,
}

impl Shop<'_> {
    pub async fn status(&self, session: &Session) -> Result<ShopStatus, ZeError> {
        let mut data = self
            .0
            .query(
                "sellerStatus",
                "query sellerStatus { seller { shop { isOpen isTimeInsideWorking } } }",
                json!({}),
                session,
            )
            .await?;
        let value = data
            .pointer_mut("/seller/shop")
            .filter(|v| v.is_object())
            .ok_or(ZeError::UnexpectedResponse {
                operation: "sellerStatus",
            })?
            .take();
        serde_json::from_value(value).map_err(|_| ZeError::UnexpectedResponse {
            operation: "sellerStatus",
        })
    }
}

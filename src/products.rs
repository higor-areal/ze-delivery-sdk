use crate::orders::{Money, money};
use crate::{Session, ZeClient, ZeError};
use serde_json::{Value, json};

const OPERATION: &str = "sellerProductInventory";
const QUERY: &str = "query sellerProductInventory($filters: ProductInventoryFiltersInput!, $pagination: PaginationInput!) {
    productInventory(filters: $filters, pagination: $pagination) {
        items { productVariantId externalCode name isAvailable pricing { consumerPrice } }
    }
}";

pub struct Products<'a>(&'a ZeClient);

impl ZeClient {
    pub fn products(&self) -> Products<'_> {
        Products(self)
    }
}

/// Available e Unavailable usam a janela de sete dias definida pelo Zé.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProductFilter {
    Available,
    Unavailable,
    All,
}

#[derive(Debug)]
pub struct Product {
    pub product_variant_id: String,
    pub external_code: Option<String>,
    pub name: Option<String>,
    pub is_available: Option<bool>,
    pub consumer_price: Option<Money>,
}

impl Product {
    fn parse(item: &Value) -> Option<Self> {
        let id = item["productVariantId"]
            .as_str()
            .filter(|id| !id.trim().is_empty())?;
        Some(Self {
            product_variant_id: id.to_owned(),
            external_code: item["externalCode"].as_str().map(str::to_owned),
            name: item["name"].as_str().map(str::to_owned),
            is_available: item["isAvailable"].as_bool(),
            consumer_price: money(&item["pricing"]["consumerPrice"]),
        })
    }
}

#[derive(Debug, Default)]
pub struct ProductPage {
    pub items: Vec<Product>,
    pub unreadable: usize,
}

impl Products<'_> {
    /// Consulta até 50 produtos. Comece na página 1 e avance até receber
    /// uma página sem itens legíveis e com zero ilegíveis.
    pub async fn list(
        &self,
        session: &Session,
        filter: ProductFilter,
        page: u32,
    ) -> Result<ProductPage, ZeError> {
        if page == 0 {
            return Err(ZeError::InvalidInput { field: "page" });
        }
        let filters = match filter {
            ProductFilter::Available => json!({"availableDays": 7}),
            ProductFilter::Unavailable => json!({"unavailableDays": 7}),
            ProductFilter::All => json!({}),
        };
        let variables = json!({"filters": filters, "pagination": {"page": page, "perPage": 50}});
        let data = self.0.query(OPERATION, QUERY, variables, session).await?;
        let items =
            data["productInventory"]["items"]
                .as_array()
                .ok_or(ZeError::UnexpectedResponse {
                    operation: OPERATION,
                })?;
        let mut result = ProductPage::default();
        for item in items {
            if let Some(product) = Product::parse(item) {
                result.items.push(product);
            } else {
                result.unreadable += 1;
            }
        }
        Ok(result)
    }
}

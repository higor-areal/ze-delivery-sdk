use crate::{Session, ZeClient, ZeError};
use serde::{Deserialize, Deserializer, de};
use serde_json::{Number, Value, json};
use std::fmt;

const QUERY: &str = "query sellerActiveOrders($search: String, $deliveryType: Int) {
    activeOrders(search: $search, deliveryType: $deliveryType) {
        number date status totalPrice customer { name }
        delivery { type code address { street complement province neighborhood city } }
        payment { type }
    }
}";

const DETAIL_QUERY: &str = "query sellerOrderDetail($number: String!) {
    sellerOrderDetail(number: $number) {
        number date status customer { name }
        items { name amount unitPrice totalPrice }
        charging { subTotal discount shippingFee total }
        statusHistories { status date }
        delivery { type code address { street complement province neighborhood city } }
        payment { type }
    }
}";

pub struct Orders<'a>(pub(crate) &'a ZeClient);

#[derive(Debug, Default)]
pub struct ActiveOrders {
    pub orders: Vec<ActiveOrder>,
    pub unreadable: usize,
}

impl Orders<'_> {
    /// Consulta o detalhe pelo número retornado na lista de pedidos.
    pub async fn detail(
        &self,
        session: &Session,
        number: &OrderNumber,
    ) -> Result<OrderDetail, ZeError> {
        let data = self
            .0
            .query(
                "sellerOrderDetail",
                DETAIL_QUERY,
                json!({"number":number.as_str()}),
                session,
            )
            .await?;
        let value = &data["sellerOrderDetail"];
        // Um número inteiro na resposta perde os zeros à esquerda.
        let requested = match value["number"].as_u64() {
            Some(found) => number.as_str().parse() == Ok(found),
            None => value["number"].as_str() == Some(number.as_str()),
        };
        requested
            .then(|| OrderDetail::parse(value))
            .flatten()
            .ok_or(ZeError::UnexpectedResponse {
                operation: "sellerOrderDetail",
            })
    }

    pub async fn active(&self, session: &Session) -> Result<ActiveOrders, ZeError> {
        let mut data = self
            .0
            .query(
                "sellerActiveOrders",
                QUERY,
                json!({"search":null,"deliveryType":null}),
                session,
            )
            .await?;
        let Value::Array(entries) = data["activeOrders"].take() else {
            return Err(ZeError::UnexpectedResponse {
                operation: "sellerActiveOrders",
            });
        };
        let mut result = ActiveOrders::default();
        for entry in entries {
            if let Some(order) = ActiveOrder::parse(&entry) {
                result.orders.push(order);
            } else {
                result.unreadable += 1;
            }
        }
        Ok(result)
    }
}

macro_rules! remote_enum {
    ($name:ident { $($variant:ident => $wire:literal),+ }) => {
        #[derive(Debug,PartialEq,Eq,Deserialize)]
        #[serde(from="String")]
        pub enum $name { $($variant,)+ Unknown(String) }
        impl From<String> for $name {
            fn from(value:String)->Self { match value.as_str() { $($wire=>Self::$variant,)+ _=>Self::Unknown(value) } }
        }
    }
}
remote_enum!(OrderStatus {
    Pending => "PENDING",
    Transfered => "TRANSFERED",
    PocAccepted => "POC_ACCEPTED",
    DmPickedUp => "DM_PICKED_UP",
    DmEnRoute => "DM_EN_ROUTE",
    DmDelivered => "DM_DELIVERED",
    Delivered => "DELIVERED",
    UserCancelled => "USER_CANCELLED",
    PocExpired => "POC_EXPIRED",
    PocAbandoned => "POC_ABANDONED",
    DmCancellationRequest => "DM_CANCELLATION_REQUEST",
    Suspect => "SUSPECT"
});
remote_enum!(DeliveryType {
    Receive => "RECEIVE",
    Turbo => "TURBO",
    Scheduled => "SCHEDULED",
    Pickup => "PICKUP"
});
remote_enum!(PaymentType {
    Pix => "PIX",
    Cash => "CASH",
    CreditCard => "CREDIT_CARD",
    OnlinePayment => "ONLINE_PAYMENT",
    Nupay => "NUPAY"
});

pub struct ActiveOrder {
    pub number: OrderNumber,
    pub date: Option<String>,
    pub status: Option<OrderStatus>,
    pub total_price: Option<Money>,
    pub customer: Option<Customer>,
    pub delivery: Option<Delivery>,
    pub payment: Option<Vec<Option<Payment>>>,
}
#[derive(Deserialize)]
#[serde(try_from = "String")]
pub struct OrderNumber(String);
impl OrderNumber {
    pub fn as_str(&self) -> &str {
        &self.0
    }
}
impl TryFrom<String> for OrderNumber {
    type Error = &'static str;
    fn try_from(s: String) -> Result<Self, Self::Error> {
        if s.trim().is_empty() {
            Err("Pedido sem número")
        } else {
            Ok(Self(s))
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub struct Money(i64);
impl Money {
    pub fn cents(&self) -> i64 {
        self.0
    }
}

impl Money {
    fn from_number(value: &Number) -> Option<Self> {
        if let Some(integer) = value.as_u64() {
            return i64::try_from(integer).ok()?.checked_mul(100).map(Self);
        }
        let cents = value.as_f64()? * 100.0;
        let rounded = cents.round();
        // Acima deste limite, f64 não distingue todos os centavos consecutivos.
        if !(0.0..(1u64 << 53) as f64).contains(&cents) {
            return None;
        }
        // Tolerância fixa em centavos: o ruído após subtrações não é proporcional ao total.
        ((rounded - cents).abs() <= 1e-6).then_some(Self(rounded as i64))
    }
}
impl<'de> Deserialize<'de> for Money {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        Self::from_number(&Number::deserialize(d)?)
            .ok_or_else(|| de::Error::custom("Valor inválido em centavos"))
    }
}

/// Exatamente 4 dígitos. Um inteiro na resposta perde os zeros à esquerda.
fn delivery_code(value: &Value) -> Option<String> {
    let code = match value {
        Value::Number(n) => format!("{:04}", n.as_u64()?),
        _ => string(value)?,
    };
    (code.len() == 4 && code.bytes().all(|c| c.is_ascii_digit())).then_some(code)
}

fn string(value: &Value) -> Option<String> {
    value.as_str().map(str::to_owned)
}

impl ActiveOrder {
    pub(crate) fn parse(value: &Value) -> Option<Self> {
        let number = match &value["number"] {
            Value::String(s) => s.clone(),
            Value::Number(n) if n.is_i64() || n.is_u64() => n.to_string(),
            _ => return None,
        };
        let customer = &value["customer"];
        let delivery = &value["delivery"];
        let address = &delivery["address"];
        Some(Self {
            number: OrderNumber::try_from(number).ok()?,
            date: string(&value["date"]),
            status: string(&value["status"]).map(OrderStatus::from),
            total_price: value["totalPrice"].as_number().and_then(Money::from_number),
            customer: customer.is_object().then(|| Customer {
                name: string(&customer["name"]),
            }),
            delivery: delivery.is_object().then(|| Delivery {
                delivery_type: string(&delivery["type"]).map(DeliveryType::from),
                code: delivery_code(&delivery["code"]),
                address: address.is_object().then(|| Address {
                    street: string(&address["street"]),
                    complement: string(&address["complement"]),
                    province: string(&address["province"]),
                    neighborhood: string(&address["neighborhood"]),
                    city: string(&address["city"]),
                }),
            }),
            payment: value["payment"].as_array().map(|items| {
                items
                    .iter()
                    .map(|item| {
                        item.is_object().then(|| Payment {
                            payment_type: string(&item["type"]).map(PaymentType::from),
                        })
                    })
                    .collect()
            }),
        })
    }
}

#[derive(Deserialize)]
pub struct Customer {
    pub name: Option<String>,
}
#[derive(Deserialize)]
pub struct Delivery {
    #[serde(rename = "type")]
    pub delivery_type: Option<DeliveryType>,
    /// Código de 4 dígitos que o cliente informa. Não registre em logs.
    /// Ainda não confirmado em uma retirada real em andamento.
    pub code: Option<String>,
    pub address: Option<Address>,
}
#[derive(Deserialize)]
pub struct Address {
    pub street: Option<String>,
    pub complement: Option<String>,
    pub province: Option<String>,
    pub neighborhood: Option<String>,
    pub city: Option<String>,
}
#[derive(Deserialize, Debug)]
pub struct Payment {
    #[serde(rename = "type")]
    pub payment_type: Option<PaymentType>,
}

macro_rules! private_debug {
    ($($name:ident),+) => {$(impl fmt::Debug for $name {
        fn fmt(&self,f:&mut fmt::Formatter<'_>)->fmt::Result {f.write_str(concat!(stringify!($name),"(***)"))}
    })+}
}
private_debug!(ActiveOrder, OrderNumber, Customer, Delivery, Address);

pub struct OrderDetail {
    pub number: OrderNumber,
    pub date: Option<String>,
    pub status: Option<OrderStatus>,
    pub customer: Option<Customer>,
    pub delivery: Option<Delivery>,
    pub payment: Option<Vec<Option<Payment>>>,
    pub items: Option<DetailList<OrderItem>>,
    pub charging: Option<Charging>,
    pub status_histories: Option<DetailList<StatusEvent>>,
}

/// Entradas legíveis, na ordem da resposta, e contagem das demais.
#[derive(Debug)]
pub struct DetailList<T> {
    pub entries: Vec<T>,
    pub unreadable: usize,
}

impl<T> DetailList<T> {
    fn parse(value: &Value, parse_entry: impl Fn(&Value) -> Option<T>) -> Option<Self> {
        let array = value.as_array()?;
        let entries: Vec<_> = array.iter().filter_map(parse_entry).collect();
        Some(Self {
            unreadable: array.len() - entries.len(),
            entries,
        })
    }
}

pub struct OrderItem {
    pub name: Option<String>,
    pub amount: Option<u64>,
    pub unit_price: Option<Money>,
    pub total_price: Option<Money>,
}
#[derive(Debug)]
pub struct Charging {
    pub sub_total: Option<Money>,
    pub discount: Option<Money>,
    pub shipping_fee: Option<Money>,
    pub total: Option<Money>,
}
pub struct StatusEvent {
    pub status: Option<OrderStatus>,
    pub date: Option<String>,
}

pub(crate) fn money(value: &Value) -> Option<Money> {
    value.as_number().and_then(Money::from_number)
}

impl OrderItem {
    fn parse(v: &Value) -> Option<Self> {
        let item = Self {
            name: string(&v["name"]),
            amount: v["amount"].as_u64(),
            unit_price: money(&v["unitPrice"]),
            total_price: money(&v["totalPrice"]),
        };
        (item.name.is_some()
            || item.amount.is_some()
            || item.unit_price.is_some()
            || item.total_price.is_some())
        .then_some(item)
    }
}

impl StatusEvent {
    fn parse(v: &Value) -> Option<Self> {
        let event = Self {
            status: string(&v["status"]).map(OrderStatus::from),
            date: string(&v["date"]),
        };
        (event.status.is_some() || event.date.is_some()).then_some(event)
    }
}

impl OrderDetail {
    fn parse(value: &Value) -> Option<Self> {
        let common = ActiveOrder::parse(value)?;
        let charging = &value["charging"];
        Some(Self {
            number: common.number,
            date: common.date,
            status: common.status,
            customer: common.customer,
            delivery: common.delivery,
            payment: common.payment,
            items: DetailList::parse(&value["items"], OrderItem::parse),
            status_histories: DetailList::parse(&value["statusHistories"], StatusEvent::parse),
            charging: charging.is_object().then(|| Charging {
                sub_total: money(&charging["subTotal"]),
                discount: money(&charging["discount"]),
                shipping_fee: money(&charging["shippingFee"]),
                total: money(&charging["total"]),
            }),
        })
    }
}
private_debug!(OrderDetail, OrderItem, StatusEvent);

# Zé Delivery SDK

Biblioteca Rust não oficial para autenticar parceiros do Zé Delivery e consultar a loja, os pedidos ativos, o histórico de pedidos e o catálogo de produtos. O cliente usa um runtime Tokio e pode ser reutilizado por vários parceiros. Cada chamada recebe suas próprias credenciais.

```rust
use ze_delivery_sdk::{Email, LoginOutcome, MfaCode, Session, ZeClient, ZeError};

async fn autenticar(
    email: &Email,
    password: &str,
    ler_codigo_do_email: impl FnOnce() -> Result<MfaCode, ZeError>,
) -> Result<Session, ZeError> {
    let ze = ZeClient::new()?;
    match ze.auth().login(email, password).await? {
        LoginOutcome::MfaRequired(challenge) => {
            let code = ler_codigo_do_email()?;
            ze.auth().confirm_code(&challenge, &code).await
        }
        LoginOutcome::Authenticated(session) => Ok(session),
    }
}
```

Crie o e-mail com `Email::new` e o código com `MfaCode::new`. Trate o código como texto para preservar zeros à esquerda. Para guardar os tokens, use `session.into_parts()` e reconstrua com `Session::from_parts(access_token, refresh_token)`. O SDK limpa o armazenamento interno de e-mail, MFA e tokens ao descartá-los. A senha emprestada e os valores extraídos ficam sob responsabilidade de quem chama. A limpeza não cobre buffers temporários de JSON, HTTP ou TLS.

[Contrato de autenticação e consultas](docs/api.md) · [Regras de contribuição](AGENTS.md)

## Desenvolvimento

```sh
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
```

A suíte de integração usa um servidor HTTP local com credenciais fictícias.

## Loja, pedidos ativos e detalhe

```rust
use ze_delivery_sdk::{Session, ZeClient, ZeError};

async fn consultar(ze: &ZeClient, session: &Session) -> Result<(), ZeError> {
    let loja = ze.shop().status(session).await?;
    let pedidos = ze.orders().active(session).await?;
    println!("Loja aberta: {:?}; pedidos legíveis: {}; ilegíveis: {}", loja.is_open, pedidos.orders.len(), pedidos.unreadable);
    if let Some(order) = pedidos.orders.first() {
        let detail = ze.orders().detail(session, &order.number).await?;
        if let Some(items) = detail.items {
            println!("Itens legíveis: {}; ilegíveis: {}", items.entries.len(), items.unreadable);
        }
    }
    Ok(())
}
```

Loja, pedidos e produtos têm consultas de leitura. A confirmação de retirada e o aceite alteram pedidos na loja. Cada chamada usa a sessão recebida. Se a consulta retornar `ZeError::SessionExpired`, quem chama decide quando refazer o login. Os totais são expostos em centavos por `Money::cents()`.

## Histórico de pedidos

O período usa texto ISO 8601 em UTC. As páginas começam em 1 e têm 50 pedidos. Avance até vir uma página sem pedidos legíveis e sem ilegíveis, sempre com um limite de páginas.

```rust
use ze_delivery_sdk::{Session, ZeClient, ZeError, history::Period};

async fn historico(ze: &ZeClient, session: &Session) -> Result<(), ZeError> {
    let period = Period {
        start: "2026-12-23T09:00:00.000Z".into(),
        end: "2026-12-24T08:59:59.000Z".into(),
    };
    // O limite evita chamadas sem fim caso a API repita páginas.
    for page in 1..=100 {
        let result = ze.orders().history(session, &period, page).await?;
        if result.orders.is_empty() && result.unreadable == 0 {
            break;
        }
        println!("Página {page}: legíveis {}; ilegíveis {}", result.orders.len(), result.unreadable);
    }
    Ok(())
}
```

## Produtos

Escolha `ProductFilter::Available`, `Unavailable` ou `All`. O exemplo conta os produtos ativados legíveis em até dez páginas e devolve None se o limite for atingido antes do fim, para uma contagem parcial não passar por total. Uma página que só contém itens ilegíveis também precisa ser percorrida.

```rust
use ze_delivery_sdk::{ProductFilter, Session, ZeClient, ZeError};

async fn count_products(ze: &ZeClient, session: &Session) -> Result<Option<usize>, ZeError> {
    let mut count = 0;
    for page in 1..=10 {
        let result = ze.products().list(session, ProductFilter::Available, page).await?;
        if result.items.is_empty() && result.unreadable == 0 {
            return Ok(Some(count));
        }
        count += result.items.len();
    }
    Ok(None)
}
```

## Confirmar uma retirada

Use o número do pedido e os quatro dígitos informados pelo cliente, preservando os zeros à esquerda.

```rust
use ze_delivery_sdk::{PickupCode, PickupOutcome, Session, ZeClient, ZeError, orders::OrderNumber};

async fn confirm(ze: &ZeClient, session: &Session, number: &OrderNumber, input: String)
    -> Result<PickupOutcome, ZeError>
{
    let code = PickupCode::new(input)?;
    ze.orders().confirm_pickup(session, number, &code).await
}
```

`Confirmed` indica confirmação e `Refused` indica recusa; a recusa chega como `Ok`, então verifique o resultado. Só `Confirmed` e `Refused` são respostas conclusivas do Zé. `InvalidInput` ocorre antes do envio. Com qualquer outro erro (rede, timeout, HTTP, `Api`, `SessionExpired` ou resposta inesperada), o resultado é desconhecido: consulte o pedido antes de tentar de novo, refazendo o login primeiro se a sessão expirou.

## Aceitar um pedido

O aceite altera o pedido na loja. A operação envia um pedido por chamada. Se outra pessoa já tiver aceitado, o Zé pode responder `NotAccepted`. Consulte o status nesse caso.

```rust
use ze_delivery_sdk::{AcceptOutcome, Session, ZeClient, ZeError, orders::OrderNumber};

async fn accept_order(ze: &ZeClient, session: &Session, number: &OrderNumber)
    -> Result<AcceptOutcome, ZeError>
{
    // Com `NotAccepted`, consulte o status com `orders().detail`.
    ze.orders().accept(session, number).await
}
```

Qualquer erro diferente de `InvalidInput` deixa o resultado desconhecido: consulte o pedido antes de tentar novamente, refazendo o login primeiro se a sessão expirou. O SDK não repete o aceite automaticamente. O aceite pelo SDK foi testado na API real com um pedido de entrega.

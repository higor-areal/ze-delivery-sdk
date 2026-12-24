# Zé Delivery SDK

Biblioteca Rust não oficial para autenticar um parceiro do Zé Delivery. O cliente usa um runtime Tokio e pode ser reutilizado por vários parceiros. Cada chamada recebe suas próprias credenciais.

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

[Contrato de autenticação](docs/api.md) · [Regras de contribuição](AGENTS.md)

## Desenvolvimento

```sh
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
```

A suíte de integração usa um servidor HTTP local com credenciais fictícias.

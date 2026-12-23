# Zé Delivery SDK

Biblioteca Rust independente e não oficial para integração com o Zé Delivery.

O projeto está na fase inicial. O crate compila sem dependências e a integração
com a API ainda está pendente.

## Desenvolvimento

Use Rust estável com suporte à edição 2024. Na raiz do repositório, rode:

```sh
cargo fmt --check
cargo clippy --locked --all-targets
cargo test --locked
```

As regras de contribuição estão em [AGENTS.md](AGENTS.md). Cada correção de bug
inclui um teste de regressão que falha antes da correção e passa depois.

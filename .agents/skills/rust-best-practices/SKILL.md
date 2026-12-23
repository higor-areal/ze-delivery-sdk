---
name: rust-best-practices
description: Oriente decisões de ownership, tratamento de erros e lints em mudanças Rust no SDK.
---

# Revisão de Rust

1. Prefira referências quando o chamador ainda possui os dados e o código só
   precisa lê-los. Mova valores quando isso expressar a responsabilidade pela
   propriedade. Revise clonagens e alocações intermediárias.
2. Retorne `Result` para falhas esperadas. Use `?` quando a conversão preservar
   o significado. Distinga falhas de transporte, de resposta e de interpretação
   do corpo quando o chamador precisar tratar cada caso.
3. Preserve as expectativas dos chamadores da API pública. Restrinja os detalhes
   de implementação aos módulos que os utilizam.
4. Rode `cargo fmt --check` e `cargo clippy --locked --all-targets` conforme o
   [README](../../../README.md).

Adaptado de [Rust Best Practices, da Apollo GraphQL](https://github.com/apollographql/skills/blob/main/skills/rust-best-practices/SKILL.md).
